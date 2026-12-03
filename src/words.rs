//! The words of an uploaded PDF, from Drive's derivative engine (S7-X2), only through Drive's declared operations at the
//! platform's gate (`uses` of the package `contracts_drive`). A contract with a PDF attached (its document, or the signed
//! copy that came back) asks Drive for the file's text, tied to the contract; when Drive says it is ready, the sink reads the
//! result and keeps the words in the contract's search text (`body_text`). Only a result for the file the contract holds now
//! is kept: a document replaced meanwhile ignores the old file's words. Where Drive is not installed, or refuses, the contract
//! saves and moves as it did. A page with no text of its own (a scan) is asked for once more, as `ocr`, where Drive can recognise it.

use crate::obj;
use async_trait::async_trait;
use ferrum_domain::util::{id, rows, s};
use ferrum_kernel::capability::Invocation;
use ferrum_kernel::outbox::Event;
use ferrum_kernel::{Ctx, Error, EventSink, Kernel, Result, Tx};
use serde_json::{Value, json};
use uuid::Uuid;

/// The package with Drive; the sink and the request exist only where it is installed.
pub(crate) const PACKAGE: &str = "contracts_drive";
const CREATE: &str = "drive.drive_derivative_request.create";
const RESULT: &str = "drive.drive_derivative_request.result";

/// Asks Drive for the text of `file`, tied to `contract`, once per contract and file (a second ask answers `repeated`).
pub(crate) async fn ask(k: &Kernel, ctx: &Ctx, tx: &mut Tx, contract: Uuid, file: Uuid) -> Result<()> {
    ask_kind(k, ctx, tx, contract, file, "text", format!("contracts:words:{contract}:{file}")).await
}

/// Asks Drive for `kind` (`text`, or `ocr` for a scanned page) of `file`, tied to `contract`, under the caller's `key`. A
/// Drive that is not there, not granted or at a version this was not built for is no reason to refuse the contract: said in
/// the log, and the contract has no words of this file.
async fn ask_kind(k: &Kernel, ctx: &Ctx, tx: &mut Tx, contract: Uuid, file: Uuid, kind: &str, key: String) -> Result<()> {
    if !ctx.schema.packages.iter().any(|p| p == PACKAGE) {
        return Ok(());
    }
    let values = json!({"values": {"source": file.to_string(), "kind": kind, "for_entity": "Contract", "for_record": contract.to_string()}});
    let ask = Invocation::new(CREATE, values).key(key);
    match k.call_tx(&crate::keys::handle(k, ctx)?, ctx, tx, &ask).await {
        Ok(_) => Ok(()),
        Err(e @ (Error::Forbidden(_) | Error::Refused { .. } | Error::Unavailable(_))) => {
            tracing::warn!(tenant = %ctx.tenant, %contract, error = %e, "Drive was not asked for the words of a contract's PDF");
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// What Drive made for `request`: its words, if it made any, and whether the file is a scan (a page with no text of its own,
/// whose words only recognition gives). The one place the result is read.
async fn words_of(k: &Kernel, ctx: &Ctx, tx: &mut Tx, request: Uuid) -> Result<(Option<String>, bool)> {
    let read = Invocation::new(RESULT, json!({"id": request.to_string()}));
    let found = match k.call_tx(&crate::keys::handle(k, ctx)?, ctx, tx, &read).await {
        Ok(found) => obj(found.result),
        Err(Error::NotFound(_)) => return Ok((None, false)),
        Err(e @ (Error::Forbidden(_) | Error::Refused { .. } | Error::Unavailable(_))) => {
            tracing::warn!(tenant = %ctx.tenant, error = %e, "Contracts could not read Drive's result");
            return Ok((None, false));
        }
        Err(e) => return Err(e),
    };
    let words = match (s(&found, "state"), s(&found, "text")) {
        (Some("Done"), Some(text)) if !text.trim().is_empty() => Some(text.to_string()),
        _ => None,
    };
    Ok((words, found["facts"]["scanned"] == true))
}

/// Hears Drive's `drive.derivative_ready` for the text, or the recognised text, of a file a contract holds.
pub struct DriveWords;

#[async_trait]
impl EventSink for DriveWords {
    async fn on_event(&self, k: &Kernel, ev: &Event) -> Result<()> {
        let p = &ev.payload;
        if ev.topic != "drive.derivative_ready" || p["for_entity"] != "Contract" || !matches!(p["kind"].as_str(), Some("text" | "ocr")) || p["state"] != "Done"
        {
            return Ok(());
        }
        let parse = |v: &Value| v.as_str().and_then(|v| v.parse::<Uuid>().ok());
        let (Some(request), Some(contract), Some(source)) = (parse(&p["request"]), parse(&p["for_record"]), parse(&p["source"])) else {
            return Ok(());
        };
        let ctx = Ctx::system(ev.tenant_id, k.registry.schema(ev.tenant_id).await?);
        let mut tx = k.db.tenant_tx(ev.tenant_id).await?;
        let doc = match k.get_tx(&ctx, &mut tx, "Contract", contract, true).await {
            Ok(doc) => doc,
            Err(Error::NotFound(_)) => return Ok(()),
            Err(e) => return Err(e),
        };
        // Only the file the contract holds now: its document, or the signed copy. A replaced one's words are nobody's.
        let held = |field: &str| crate::contract::file_of(&doc, field) == Some(source);
        let (is_document, is_signed) = (held("document"), held("signed_document"));
        if !is_document && !is_signed {
            return Ok(());
        }
        // A typed contract's words are its body's; a PDF's words are kept where the contract has none of its own (a
        // contract recorded signed elsewhere has the signed copy's).
        let typed = rows(&doc, "versions").last().is_some_and(|v| s(v, "text").is_some_and(|t| !t.is_empty()));
        let empty = s(&doc, "body_text").is_none_or(|t| t.trim().is_empty());
        if (is_document && typed) || (!is_document && !empty) {
            return Ok(());
        }
        let (words, scanned) = words_of(k, &ctx, &mut tx, request).await?;
        let Some(words) = words else {
            // A page with no text of its own: recognition is asked of Drive once for this file, and its words come the same way.
            if p["kind"] == "text" && scanned {
                ask_kind(k, &ctx, &mut tx, contract, source, "ocr", format!("contracts:ocr:{contract}:{source}")).await?;
                tx.commit().await?;
            }
            return Ok(());
        };
        if s(&doc, "body_text") == Some(words.as_str()) {
            return Ok(());
        }
        k.set_values_tx(&ctx, &mut tx, "Contract", id(&doc, "id").unwrap_or(contract), obj(json!({"body_text": words}))).await?;
        tx.commit().await?;
        Ok(())
    }
}
