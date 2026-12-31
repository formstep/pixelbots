//! Results for a paired phone: completed work and bounded picture pieces.
//! No file reads, arbitrary picture ids or result events pass this surface.
//! Local clients keep their whole-picture result calls.

use crate::daemon::Daemon;
use crate::redaction;
use crate::rpc::{Failure, host, results::info};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use forge_core::digest::sha256_hex;
use forge_proto::{PictureSide, ResultInfo, phone};
use forge_store::results::{self, Picture, Side};

pub(crate) async fn list(
    daemon: &Daemon,
    p: phone::ResultListParams,
) -> Result<Vec<ResultInfo>, Failure> {
    let host = host(daemon, Some(&p.factory))?;
    let limit = p.limit.min(200);
    let shown = host
        .store
        .read(move |c| results::finished_list(c, limit))
        .await?;
    let secrets = redaction::for_factory(daemon, &host).await;
    Ok(shown.into_iter().map(|r| info(r, &secrets)).collect())
}

pub(crate) async fn picture(
    daemon: &Daemon,
    p: phone::ResultPictureParams,
) -> Result<phone::ResultPicturePiece, Failure> {
    let host = host(daemon, Some(&p.factory))?;
    let card =
        i64::try_from(p.card).map_err(|_overflow| Failure::invalid("invalid card number"))?;
    let side = match p.side {
        PictureSide::Before => Side::Before,
        PictureSide::After => Side::After,
    };
    let found = host
        .store
        .read(move |c| results::finished_picture(c, card, side))
        .await?;
    let found = found
        .ok_or_else(|| Failure::not_found(format!("card #{} shows no such picture", p.card)))?;
    piece(&found, &p)
}

fn piece(
    picture: &Picture,
    p: &phone::ResultPictureParams,
) -> Result<phone::ResultPicturePiece, Failure> {
    let total = picture.bytes.len();
    if total == 0 || total > phone::RESULT_PICTURE_BYTES {
        return Err(Failure::invalid(
            "this result picture is too large or empty",
        ));
    }
    let offset = usize::try_from(p.offset)
        .map_err(|_overflow| Failure::invalid("invalid picture offset"))?;
    if offset >= total || offset % phone::RESULT_PIECE_BYTES != 0 {
        return Err(Failure::invalid("invalid picture offset"));
    }
    if offset > 0 && p.sha256.is_none() {
        return Err(Failure::invalid("the next picture piece needs its sha256"));
    }
    let sha256 = sha256_hex(&picture.bytes);
    if p.sha256.as_ref().is_some_and(|hash| *hash != sha256) {
        return Err(Failure::conflict(
            "this result picture changed; read it again",
        ));
    }
    let end = (offset + phone::RESULT_PIECE_BYTES).min(total);
    Ok(phone::ResultPicturePiece {
        mime_type: picture.mime_type.clone(),
        offset: p.offset,
        total: u32::try_from(total).expect("a result picture fits in u32"),
        sha256,
        data: STANDARD.encode(&picture.bytes[offset..end]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{Response, code};

    fn params(offset: u32, sha256: Option<String>) -> phone::ResultPictureParams {
        phone::ResultPictureParams {
            factory: "acme".into(),
            card: 83,
            side: PictureSide::After,
            offset,
            sha256,
        }
    }

    fn picture(bytes: usize) -> Picture {
        Picture {
            mime_type: "image/png".into(),
            bytes: vec![7; bytes],
        }
    }

    #[test]
    fn even_the_largest_picture_is_returned_in_bounded_pieces() {
        let original = picture(phone::RESULT_PICTURE_BYTES);
        let mut p = params(0, None);
        let mut joined = Vec::new();
        while joined.len() < original.bytes.len() {
            let part = piece(&original, &p).unwrap();
            let bytes = STANDARD.decode(&part.data).unwrap();
            assert!(!bytes.is_empty() && bytes.len() <= phone::RESULT_PIECE_BYTES);
            assert_eq!(part.offset as usize, joined.len());
            assert_eq!(part.total as usize, original.bytes.len());
            assert_eq!(part.sha256, sha256_hex(&original.bytes));
            let line = serde_json::to_vec(&Response::ok(1, &part)).unwrap();
            assert!(line.len() < 300_000, "well below the phone line limit");
            joined.extend(bytes);
            p.offset = u32::try_from(joined.len()).unwrap();
            p.sha256 = Some(part.sha256);
        }
        assert_eq!(joined, original.bytes);
    }

    #[test]
    fn invalid_offsets_missing_hashes_and_changed_pictures_are_refused() {
        let original = picture(phone::RESULT_PICTURE_BYTES);
        for offset in [1, 196_607, 2_097_152, u32::MAX] {
            assert_eq!(
                piece(&original, &params(offset, None))
                    .unwrap_err()
                    .into_rpc()
                    .code,
                code::INVALID_PARAMS
            );
        }
        assert_eq!(
            piece(&original, &params(196_608, None))
                .unwrap_err()
                .into_rpc()
                .code,
            code::INVALID_PARAMS
        );
        for hash in ["", "another picture", &"0".repeat(64)] {
            assert_eq!(
                piece(&original, &params(196_608, Some(hash.into())))
                    .unwrap_err()
                    .into_rpc()
                    .code,
                code::CONFLICT
            );
        }
        for size in [0, phone::RESULT_PICTURE_BYTES + 1] {
            assert_eq!(
                piece(&picture(size), &params(0, None))
                    .unwrap_err()
                    .into_rpc()
                    .code,
                code::INVALID_PARAMS
            );
        }
    }
}
