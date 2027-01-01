//! A phone's Results reads: explicit factory, and bounded picture pieces.
//! A picture is addressed only by its result's card and side, never a path
//! or an attachment id. Local Mac clients keep their existing whole image.

use crate::PictureSide;
use serde::{Deserialize, Serialize};

/// Raw bytes in one piece (256 KiB as base64, well below a 6 MiB line).
pub const RESULT_PIECE_BYTES: usize = 192 * 1024;
/// The largest stored result picture; reassembly must not exceed this.
pub const RESULT_PICTURE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultListParams {
    pub factory: String,
    #[serde(default = "crate::methods::default_limit")]
    pub limit: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<crate::ResultCursor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultPictureParams {
    pub factory: String,
    pub card: u64,
    pub side: PictureSide,
    /// Byte offset in the original picture; zero for the first piece.
    #[serde(default)]
    pub offset: u32,
    /// The first piece's hash, required after offset zero. Prevents joining
    /// parts of two results if the bot replaces one during the read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultPicturePiece {
    pub mime_type: String,
    pub offset: u32,
    pub total: u32,
    /// SHA-256 of the whole stored picture, lowercase hex.
    pub sha256: String,
    /// Base64 of at most `RESULT_PIECE_BYTES` stored bytes. No filesystem
    /// path accompanies it.
    pub data: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{read, refused};
    use serde_json::json;

    #[test]
    fn results_require_a_factory_and_pictures_accept_no_path_or_attachment() {
        let first: ResultPictureParams = read(json!({"factory":"acme","card":83,"side":"after"}));
        assert_eq!((first.offset, first.sha256), (0, None));
        refused::<ResultListParams>(json!({"limit":20}));
        refused::<ResultListParams>(json!({"project":"shop","before":{"at_ms":7,"card":83}}));
        for extra in [
            json!({"path":".env"}),
            json!({"offset":200}),
            json!({"limit":-1}),
            json!({"before":{"at_ms":7,"card":-1}}),
            json!({"before":{"at_ms":7,"card":83,"file":".env"}}),
        ] {
            let mut params = json!({"factory":"acme","project":"shop"});
            params
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            refused::<ResultListParams>(params);
        }
        for extra in [
            json!({"path":"/etc/passwd"}),
            json!({"picture":1}),
            json!({"file":".env"}),
        ] {
            let mut params = json!({"factory":"acme","card":83,"side":"after"});
            params
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            refused::<ResultPictureParams>(params);
        }
        refused::<ResultPictureParams>(json!({"card":83,"side":"after"}));
        refused::<ResultPictureParams>(json!({"factory":"acme","card":83,"side":"both"}));
        refused::<ResultPictureParams>(
            json!({"factory":"acme","card":83,"side":"after","offset":-1}),
        );
    }
}
