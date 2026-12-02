//! Signature through Sign, only through Sign's declared operations at the platform's gate (`uses` in the package; the
//! app's vault handle, `keys.rs`, proves the calls are Contracts'). An approved contract with its PDF goes to Sign as a request, to its signatories in
//! their order (equal orders sign at the same time); a contract that names none goes to the counterparty, then the
//! organisation's signatory. Each signatory's box is on the document's last page, the signature page its type's
//! template ends with: two columns of blocks, one per signatory in the order listed. Upkeep follows the request:
//! completed, the contract is signed with the sealed PDF; declined, expired or voided, it is approved again,
//! saying so.

use crate::obj;
use async_trait::async_trait;
use ferrum_domain::util::{id, rows, s};
use ferrum_kernel::capability::Invocation;
use ferrum_kernel::outbox::Event;
use ferrum_kernel::{Ctx, Doc, Error, EventSink, Kernel, Result, Tx};
use serde_json::{Value, json};
use uuid::Uuid;

/// Sign's operations Contracts uses, each declared in its package (`uses`) with the versions it was built for.
const CREATE: &str = "sign.sign_request.create";
const UPDATE: &str = "sign.sign_request.update";
const SEND: &str = "sign.sign_request.send";
const READ: &str = "sign.sign_request.read";

/// Sign's operation `capability` on `input`, as Contracts, for `ctx`'s person, in `tx`, once per `key` (none for a
/// read): the record it made or read, or the action's answer.
async fn call(k: &Kernel, ctx: &Ctx, tx: &mut Tx, capability: &str, input: Value, key: Option<String>) -> Result<Doc> {
    let mut inv = Invocation::new(capability, input);
    if let Some(key) = key {
        inv = inv.key(key);
    }
    Ok(obj(k.call_tx(&crate::keys::handle(k, ctx)?, ctx, tx, &inv).await?.result))
}

/// Signature blocks a signature page holds: two columns of six.
pub(crate) const PER_PAGE: usize = 12;

/// Where the `n`th signatory's box (from 0) sits on the signature page, in points from the page's top left, as the
/// packaged templates lay their blocks out.
pub(crate) fn place(n: usize) -> (i64, i64) {
    let x = if n.is_multiple_of(2) { 72 } else { 320 };
    (x, 120 + (n / 2) as i64 * 110 + 30)
}

/// Sends `contract` for signature and returns the Sign request's id. Its checks read as `ctx` (the system); Sign's
/// operations are called for `person`, who is their receipts' actor.
pub(crate) async fn send(k: &Kernel, person: &Ctx, ctx: &Ctx, tx: &mut Tx, contract: &Doc) -> Result<Uuid> {
    let document = s(contract, "document").ok_or_else(|| {
        Error::field("document", "it left its draft without the PDF to sign, which is part of its terms: draft it again with the PDF attached")
    })?;
    // Sign signs a PDF. Where the server has no PDF service a typed contract's body is kept as a page (HTML), and
    // whatever the content type says, a file that is not a PDF is refused here, before a request is made.
    if let Some(file) = crate::contract::file_of(contract, "document") {
        let (_, _, bytes) = k.read_file(ctx, file).await?;
        if !bytes.starts_with(b"%PDF-") {
            return Err(Error::invalid(
                "its body is a page, not a PDF: this server has no PDF service (FERRUM_PDF_URL), and Sign signs PDFs only. It stays approved with its page as the document: set the service up and send it again, or sign it elsewhere and record the signed copy",
            ));
        }
    }
    let listed = rows(contract, "signatories");
    let signers: Vec<Value> = if listed.is_empty() {
        let counterparty = s(contract, "counterparty_email").ok_or_else(|| Error::field("counterparty_email", "is where the request goes"))?;
        let signatory: Option<(Option<String>, Option<String>)> =
            sqlx::query_as("select signatory_name, signatory_email from e_contract_settings where tenant_id = $1 limit 1")
                .bind(ctx.tenant)
                .fetch_optional(&mut **tx)
                .await?;
        let Some((Some(name), Some(email))) = signatory else {
            return Err(Error::invalid("name the organisation's signatory in Contract Settings first, or list the contract's signatories"));
        };
        vec![
            json!({"role": "Counterparty", "name": s(contract, "counterparty_name"), "email": counterparty, "signing_order": 1}),
            json!({"role": "Organisation", "name": name, "email": email, "signing_order": 2}),
        ]
    } else {
        // Sign tells signers apart by role: a role used twice is numbered.
        let mut seen = std::collections::HashMap::<String, usize>::new();
        listed
            .iter()
            .map(|r| {
                let role = s(r, "role").unwrap_or("Signatory").to_string();
                let n = seen.entry(role.clone()).and_modify(|n| *n += 1).or_insert(1);
                let role = if *n > 1 { format!("{role} {n}") } else { role };
                json!({"role": role, "name": s(r, "name"), "email": s(r, "email"), "signing_order": r.get("signing_order").and_then(Value::as_i64).unwrap_or(1)})
            })
            .collect()
    };
    if signers.len() > PER_PAGE {
        return Err(Error::field("signatories", format!("at most {PER_PAGE} fit the signature page")));
    }
    let mode = if signers.iter().all(|r| r["signing_order"] == signers[0]["signing_order"]) { "Parallel" } else { "Sequential" };
    // An attached PDF of a contract with no type and no signatories keeps the two boxes it always had.
    let legacy = listed.is_empty() && s(contract, "kind").is_none();
    let fields = |page: i64| -> Value {
        signers
            .iter()
            .enumerate()
            .map(|(n, r)| {
                let (x, y) = if legacy { (72, 600 + 80 * n as i64) } else { place(n) };
                json!({"role": r["role"], "field_type": "Signature", "label": format!("{} signature", r["role"].as_str().unwrap_or_default()), "required": true,
                       "page": page, "x": x, "y": y, "width": 200, "height": 50})
            })
            .collect()
    };
    let contract_id = s(contract, "id").ok_or_else(|| Error::internal("a contract without an id"))?;
    // One request per send: a contract sent back and sent again names its previous request, so its next key is new.
    let previous = s(contract, "sign_request").unwrap_or("first");
    let values = json!({
        "title": s(contract, "title"), "document": document, "signing_mode": mode,
        "message": match s(contract, "approved_digest") {
            Some(d) => format!("Please sign {}, approved as {}", s(contract, "title").unwrap_or("the contract"), &d[..12.min(d.len())]),
            None => format!("Please sign {}", s(contract, "title").unwrap_or("the contract")),
        },
        "reference_entity": "Contract", "reference_id": contract_id,
        "signers": signers,
        "fields": fields(1),
    });
    let draft = call(k, person, tx, CREATE, json!({"values": values}), Some(format!("sign:{contract_id}:{previous}"))).await?;
    let request = id(&draft, "id").ok_or_else(|| Error::internal("a sign request without an id"))?;
    // The signatures go on the last page, once Sign has measured the document.
    let pages = draft.get("page_count").and_then(Value::as_i64).unwrap_or(1);
    if pages > 1 {
        let place = json!({"id": request.to_string(), "values": {"fields": fields(pages)}});
        call(k, person, tx, UPDATE, place, Some(format!("sign-place:{request}"))).await?;
    }
    call(k, person, tx, SEND, json!({"id": request.to_string(), "params": {}}), Some(format!("sign-send:{request}"))).await?;
    Ok(request)
}

/// The package that gives a contract its button and its link to a Sign request; the sink and the upkeep step exist only where
/// it is installed (Sign is installed with it).
pub(crate) const PACKAGE: &str = "contracts_sign";

/// What reading Sign's request for a contract came to.
enum Settled {
    /// Followed: the contract moved on, or its request has not ended.
    Done,
    /// Sign's request cannot be read here (not granted, or Sign at a version this was not built for): follow nothing more.
    Unreadable,
}

/// One contract out for signature, moved on as its Sign request has: `contract`, whose row `tx` holds locked and still
/// Out for Signature on `request`. A request that has not ended leaves it as it is. The one place the contract is signed or
/// sent back, whether Sign's event or the upkeep brought us here.
async fn settle(k: &Kernel, ctx: &Ctx, tx: &mut Tx, contract: Uuid, request: Uuid) -> Result<Settled> {
    let found = match call(k, ctx, tx, READ, json!({"id": request.to_string()}), None).await {
        Ok(found) => found,
        Err(Error::NotFound(_)) => return Ok(Settled::Done),
        Err(e @ (Error::Forbidden(_) | Error::Refused { .. } | Error::Unavailable(_))) => {
            tracing::warn!(tenant = %ctx.tenant, error = %e, "Contracts could not read Sign's requests: signatures are not followed now");
            return Ok(Settled::Unreadable);
        }
        Err(e) => return Err(e),
    };
    let values: Value = match s(&found, "status") {
        Some("Completed") => {
            // Signed on the workspace's day of the moment Sign completed, not the UTC day.
            let completed: Option<chrono::NaiveDate> = match s(&found, "completed_at") {
                Some(at) => {
                    sqlx::query_scalar("select ($1::timestamptz at time zone $2)::date").bind(at).bind(&ctx.schema.timezone).fetch_one(&mut **tx).await?
                }
                None => None,
            };
            // The sealed PDF is Sign's, kept with its audit and read only by who may read that. The
            // contract keeps a copy of its own, which whoever reads the contract may open.
            let sealed = s(&found, "sealed_document").map(str::to_string);
            let signed = match sealed.as_deref().and_then(|u| u.rsplit('/').next()).and_then(|f| f.parse::<Uuid>().ok()) {
                Some(file) => {
                    let copy = k.copy_file(ctx, file, Some(("Contract", contract))).await?;
                    // The signed copy's words, where Drive is installed (S7-X2).
                    let url = copy.get("url").and_then(Value::as_str).map(str::to_string);
                    if let Some(copied) = url.as_deref().and_then(|u| u.rsplit('/').next()).and_then(|f| f.parse::<Uuid>().ok()) {
                        crate::words::ask(k, ctx, tx, contract, copied).await?;
                    }
                    url
                }
                None => sealed,
            };
            json!({"status": "Signed", "signed_document": signed, "signed_on": completed.map(|c| c.to_string())})
        }
        Some(st @ ("Declined" | "Expired" | "Voided")) => {
            json!({"status": "Approved", "decision_note": format!("The signature request was {}: send it again", st.to_lowercase())})
        }
        _ => return Ok(Settled::Done),
    };
    k.set_values_tx(ctx, tx, "Contract", contract, obj(values)).await?;
    Ok(Settled::Done)
}

/// Contracts out for signature that the events did not move on (an event is wake-up enough, but a workspace that had
/// requests out before the sink was heard, or a Sign that could not be read then, is caught here). Each is locked first:
/// a second upkeep at once waits, then finds it moved on and leaves it, so the sealed PDF is copied once.
pub(crate) async fn follow(k: &Kernel, ctx: &Ctx, tx: &mut Tx) -> Result<()> {
    if !ctx.schema.packages.iter().any(|p| p == PACKAGE) {
        return Ok(());
    }
    let out: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "select id, sign_request from e_contract where tenant_id = $1 and status = 'Out for Signature' and sign_request is not null order by id for update",
    )
    .bind(ctx.tenant)
    .fetch_all(&mut **tx)
    .await?;
    for (contract, request) in out {
        if let Settled::Unreadable = settle(k, ctx, tx, contract, request).await? {
            return Ok(());
        }
    }
    Ok(())
}

/// Hears Sign's events about a request that was made for a contract (`sign.request_completed|declined|expired|voided`, which
/// carry the `reference_entity` and `reference_id` the request was made with). The event only says which contract to look
/// at: what Sign holds for the request is read through the gate, as the upkeep reads it. Only the request the contract
/// waits on is heard, once: a repeat of the event, or one of an earlier request, finds it moved on.
pub struct SignEvents;

#[async_trait]
impl EventSink for SignEvents {
    async fn on_event(&self, k: &Kernel, ev: &Event) -> Result<()> {
        if !matches!(ev.topic.as_str(), "sign.request_completed" | "sign.request_declined" | "sign.request_expired" | "sign.request_voided")
            || ev.payload["reference_entity"] != "Contract"
        {
            return Ok(());
        }
        let (Some(request), Some(contract)) = (ev.record_id, ev.payload["reference_id"].as_str().and_then(|v| v.parse::<Uuid>().ok())) else {
            return Ok(());
        };
        let ctx = Ctx::system(ev.tenant_id, k.registry.schema(ev.tenant_id).await?);
        let mut tx = k.db.tenant_tx(ev.tenant_id).await?;
        let held: Option<(String, Option<Uuid>)> = sqlx::query_as("select status, sign_request from e_contract where tenant_id = $1 and id = $2 for update")
            .bind(ev.tenant_id)
            .bind(contract)
            .fetch_optional(&mut *tx)
            .await?;
        if !matches!(held, Some((ref status, Some(r))) if status == "Out for Signature" && r == request) {
            return Ok(());
        }
        settle(k, &ctx, &mut tx, contract, request).await?;
        tx.commit().await?;
        Ok(())
    }
}
