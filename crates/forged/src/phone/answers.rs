//! What a phone may answer, and whether what it signed holds
//! (docs/spec-relay.md §6.1, §6.2). A mention is seen or dismissed, and an
//! ask for permission, of a budget, for a run to start or at a gate is
//! allowed once or denied, signed after Face ID. A Done yes is signed too;
//! what's missing goes through card chat. Every other ask is the Mac's.
//!
//! `rpc::approvals` asks this for each answer of a phone, so what the Mac's
//! clients are allowed widens nothing here. The checks are the spec's six, in
//! its order: [`check`] has the first two, before the ask is looked at any
//! further; that it still waits is `rpc::approvals`' own; [`ToHold::holds`]
//! has the rest, but for the last, which is the store's as it takes the
//! answer.

use super::{Phones, conflict};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use forge_core::approval::{ApprovalKind, Signed, Via};
use forge_phone::answer::{Answer, Answered, RequestId};
use forge_phone::keys::{KeyHash, PublicKey};
use forge_phone::relay::Hex;
use forge_proto::phone::SignedAnswer;
use forge_proto::{
    ApprovalInfo, ApprovalResolveParams, ApprovalStatus, Ask, AskTarget, GrantScope, RpcError, code,
};
use serde::Serialize;
use sha2::{Digest as _, Sha256};

/// Who gives an answer.
#[derive(Debug)]
pub(crate) enum Answerer {
    /// You, on this Mac.
    Mac,
    Phone {
        number: u32,
        /// `None`: it signed nothing.
        signed: Option<SignedRequest>,
    },
}

/// What a phone signed its answer with, and the id of the request that
/// brought it, which is signed too.
#[derive(Debug)]
pub(crate) struct SignedRequest {
    pub(crate) signed: SignedAnswer,
    pub(crate) request_id: String,
}

/// What a phone's signed answer is held against, all of it forged's own.
#[derive(Debug, Clone, Copy)]
pub(super) struct Signer {
    /// Whether this Mac takes signed answers.
    pub(super) is_taken: bool,
    /// The phone's answer key; `None` if it has none, or isn't paired.
    pub(super) key: Option<PublicKey>,
    /// The hash of the key phones know this Mac by. `None`: it's not at hand
    /// while no phone can be connected.
    pub(super) mac: Option<KeyHash>,
}

/// What [`check`] let through.
#[derive(Debug)]
pub(crate) enum Claim {
    /// It needs no signature.
    Unsigned {
        number: u32,
    },
    Signed(Box<ToHold>),
}

/// A signed answer that isn't checked against its ask yet.
#[derive(Debug)]
pub(crate) struct ToHold {
    number: u32,
    answer: Answer,
    key: PublicKey,
    mac: Option<KeyHash>,
    request: SignedRequest,
}

fn forbidden(why: &str) -> RpcError {
    RpcError::new(code::FORBIDDEN, why)
}

/// How a phone answers an ask of a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// As anyone on the Mac does, without a signature.
    Unsigned,
    Signed,
    MacOnly,
}

/// By its name alone: a kind that's added is the Mac's before anyone thinks
/// of it.
fn row(kind: ApprovalKind) -> Row {
    match kind {
        // `approval.resolve` refuses a question from anyone, and says what
        // answers it.
        ApprovalKind::Mention | ApprovalKind::Question => Row::Unsigned,
        ApprovalKind::Permission
        | ApprovalKind::Budget
        | ApprovalKind::RunStart
        | ApprovalKind::Gate
        | ApprovalKind::Done => Row::Signed,
        _ => Row::MacOnly,
    }
}

/// The answer `p`, if a phone may give it to an ask of this `kind`, and how.
fn may_give(kind: ApprovalKind, p: &ApprovalResolveParams) -> Result<(Row, Answer), RpcError> {
    let answer = match p.answer {
        GrantScope::Once => Answer::Once,
        GrantScope::Deny => Answer::Deny,
        GrantScope::Run | GrantScope::Mac | GrantScope::Team => {
            let why = "a phone answers once or deny; keep a rule on the Mac";
            return Err(forbidden(why));
        }
    };
    if p.command.is_some() {
        return Err(forbidden("a phone can't edit a command"));
    }
    let row = row(kind);
    if row == Row::MacOnly {
        return Err(forbidden("answer this on the Mac"));
    }
    if row == Row::Signed && p.words.is_some() {
        // The bot would read them, and they're not in what's signed.
        return Err(forbidden(
            "a phone's answer takes no words; say why on the Mac",
        ));
    }
    if kind == ApprovalKind::Done && answer == Answer::Deny {
        return Err(forbidden("say what's missing in the card's chat"));
    }
    Ok((row, answer))
}

/// The first two checks: whether phone `number` may give the answer `p` to
/// an ask of this `kind`, and has signed it if it has to.
pub(crate) async fn check(
    phones: &Phones,
    kind: ApprovalKind,
    p: &ApprovalResolveParams,
    (number, signed): (u32, Option<SignedRequest>),
) -> Result<Claim, RpcError> {
    let (row, answer) = may_give(kind, p)?;
    if row != Row::Signed {
        return Ok(Claim::Unsigned { number });
    }
    let against = phones.signer(number).await?;
    to_hold(against, (number, answer), signed).map(|it| Claim::Signed(Box::new(it)))
}

fn to_hold(
    against: Signer,
    (number, answer): (u32, Answer),
    signed: Option<SignedRequest>,
) -> Result<ToHold, RpcError> {
    let Signer { is_taken, key, mac } = against;
    if !is_taken {
        return Err(forbidden("this Mac takes that answer on the Mac only"));
    }
    let Some(key) = key else {
        let why = "this phone has no answer key; answer on the Mac";
        return Err(forbidden(why));
    };
    let request = signed.ok_or_else(|| forbidden("this answer needs Face ID on the phone"))?;
    Ok(ToHold {
        number,
        answer,
        key,
        mac,
        request,
    })
}

impl ToHold {
    /// The rest of the checks, on the ask `asked` of `factory` as the phone
    /// would be sent it now: that it's sent whole, is what was shown, and is
    /// what was signed for. What's kept with the answer then.
    pub(crate) fn holds(self, factory: &str, asked: &ApprovalInfo) -> Result<Via, RpcError> {
        let shown = shown(factory, asked).ok_or_else(|| {
            forbidden("a phone isn't shown all of this ask; answer it on the Mac")
        })?;
        let SignedRequest { signed, request_id } = self.request;
        if signed.shown != shown.to_string() {
            return Err(conflict("the ask changed since it was shown; look again"));
        }
        let mac = self
            .mac
            .ok_or_else(|| conflict("this Mac's keys aren't at hand; try again"))?;
        let unsigned = || forbidden("the answer's signature doesn't match");
        let answered = Answered {
            mac: &mac,
            factory,
            approval: asked.id,
            answer: self.answer,
            shown: &shown,
            request: RequestId::parse(&request_id).ok_or_else(unsigned)?,
        };
        let message = answered.message().map_err(conflict)?;
        let signature = STANDARD
            .decode(&signed.signature)
            .map_err(|_not_base64| unsigned())?;
        if !self.key.signed(&message, &signature) {
            return Err(unsigned());
        }
        Ok(Via {
            phone: self.number,
            signed: Some(Signed {
                shown: signed.shown,
                signature: signed.signature,
            }),
        })
    }
}

/// What of an ask is hashed, in this order (§6.2).
#[derive(Serialize)]
struct Shown<'a> {
    factory: &'a str,
    id: u64,
    run: Option<u64>,
    requested_by: &'a str,
    channel: Option<&'a str>,
    ask: &'a Ask,
}

/// The hash of an ask of `factory` as a phone is sent it, which its answer
/// signs. `None`: it waits no more, a phone signs no answer to its kind, or
/// not all of it is sent.
pub(crate) fn shown(factory: &str, asked: &ApprovalInfo) -> Option<Hex<32>> {
    let kind = ApprovalKind::parse(asked.ask.kind().as_str())?;
    if asked.status != ApprovalStatus::Pending || row(kind) != Row::Signed || !is_whole(&asked.ask)
    {
        return None;
    }
    let shown = Shown {
        factory,
        id: asked.id,
        run: asked.run,
        requested_by: &asked.requested_by,
        channel: asked.channel.as_deref(),
        ask: &asked.ask,
    };
    let json = serde_json::to_vec(&shown).expect("an ask is JSON");
    let hash = Sha256::new()
        .chain_update(b"forge-phone ask v1\0")
        .chain_update(json);
    Some(Hex(hash.finalize().into()))
}

/// Whether all that a yes would do is in the ask. A long change is cut, and
/// one that forged can't tell isn't there at all; whatever else is asked is
/// sent as it is.
fn is_whole(ask: &Ask) -> bool {
    if let Ask::Done(done) = ask {
        // A branch without an arrival description leaves out what a yes
        // brings in. Don't sign a guess after a failed repository read.
        return done
            .branch
            .as_ref()
            .is_none_or(|branch| branch.by_pull_request || branch.comes_in.is_some());
    }
    let Ask::Permission(asked) = ask else {
        return true;
    };
    match &asked.target {
        AskTarget::File { op, write, .. } => match (op, write) {
            (_, Some(write)) => write.more == 0,
            (forge_proto::FileOp::Write, None) => false,
            (forge_proto::FileOp::Read | forge_proto::FileOp::Delete, None) => true,
        },
        AskTarget::Edit(asked) => {
            let change = asked.description.as_ref();
            change.is_none_or(|change| change.more == 0)
        }
        AskTarget::Command { .. }
        | AskTarget::Card { .. }
        | AskTarget::Comment { .. }
        | AskTarget::Move(_)
        | AskTarget::Tool { .. } => true,
    }
}

#[cfg(test)]
mod tests;
