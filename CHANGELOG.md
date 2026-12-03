# Changelog

## 0.16.0

Needs the same platform as 0.15.0. Packages: `contracts` 0.12.2 (unchanged), `contracts_drive` 0.1.0 (new). New connector app
`contracts-drive` (`connectors/drive/app.yaml`, `CONNECTOR_DRIVE_MANIFEST`), which needs Drive 0.25 or later with its derivative
engine (package `drive` 0.4).

- **The words of an uploaded PDF.** Where Drive is installed, a PDF attached to a contract is asked of Drive for its text when it is
  frozen as a version, and so is a signed copy when it comes back or is recorded; Drive's answer (its event
  `drive.derivative_ready`) is kept in the contract's search text, so a contract is found by what its PDF says. Only the file the
  contract holds now is kept: an answer for a replaced document is ignored; a typed contract keeps its body's own words; a repeat of
  the event or of the request changes nothing. A scan (a page Drive says has no text of its own) is asked for once more, as
  recognition, where Drive has a recognition service. Without Drive, nothing changes.
- **Every connector installable.** The connectors with Parties, Projects, CRM, Selling, Buying and HR each have their manifest
  (`connectors/<name>/app.yaml`, constants `CONNECTOR_*_MANIFEST`) and `CONNECTOR_MANIFESTS` lists all eight for the server.

## 0.15.0

Needs the platform with dashboards (Studio, S8). The app now ships a dashboard, "Contracts": number cards for contracts out for signature, active, ending in 90 days and obligations due and overdue, and charts of contracts by state and by type, ending by month and days from draft to signed. It is shared with Contract Manager, Contract Approver and Legal; each person sees only the figures of what they may read, so a confidential contract counts only for who may read it. Package `contracts` 0.12.2. No database change.

## 0.14.1

The app now says what an agent's calls are (AG-4). Approving, recording a signed copy, renewing and terminating a contract, sending it for signature, and changing settings, clause approval, confidentiality or readers stay a person's decision; withdrawing and terminating a contract are destructive. Nothing leaves or moves money. Packages `contracts` 0.12.1 and `contracts_sign` 0.1.1. No code or database change.

## 0.14.0

Needs the same platform as 0.13.0. Packages: `contracts` 0.12.0 (no longer depends on Sign: Send for Signature, the
Sign Request field and Sign's records for Contract Managers moved out), `contracts_sign` 0.1.0 (new). New connector app
`contracts-sign` (`connectors/sign/app.yaml`, `CONNECTOR_MANIFEST`), which the platform's server lists beside Contracts.

- **Contracts installs without Sign.** Its app no longer requires Sign; without it nothing is sent for signature and a
  copy signed elsewhere is recorded as before.
- **Through the gate, heard by event.** `contracts_sign` carries what depended on Sign: the action Send for Signature,
  the Sign Request field (the same column, taken over), the four `uses` of Sign at `^0.3` and the read of Sign's
  requests. Its sink hears `sign.request_completed|declined|expired|voided` for a contract, locks the contract, reads
  the request through the gate and signs it or approves it again, once; an event of an earlier request, of another record
  or of a request that has not ended moves nothing. The upkeep still sweeps what an event missed.
- **Reports read only what the caller may read.** A grouping of Contracts by State chosen over a field the caller cannot read
  (Owner, Type, Category) is refused; with none chosen the first they can read is used; a report that filters by a hidden
  field (Contracts Ending, Obligations Due, Days from Draft to Signed) is refused; a column of a hidden field (Value,
  Counterparty, an obligation's owner) is left out with its values and its total, and the order never uses a hidden Value.

## 0.13.0

Needs the same platform as 0.12.1, with customer accounts (S4-P4). The `contracts` package is 0.11.0 (a portal role).

- **Counterparty** (portal role, held by every customer): reads the contracts that name their address as the
  counterparty or among the signatories once they are out for signature, signed, active, expired or terminated. Read
  only. A draft, one in review, an approved one not yet sent and a withdrawn request are never shown, nor another
  party's contract, a confidential one that does not name them, or what staff keep (playbook score, approval notes,
  versions, clauses, owner, readers, renewal notices). Its page is Studio's generic portal page, so Studio shows it.

## 0.12.1

Needs the same platform as 0.12.0. The `contracts` package is 0.10.1; it needs Sign 0.5 or later (package `sign` 0.3).

- Contracts uses Sign's operations (`sign.sign_request.create`, `.update`, `.send`, `.read`) at `^0.3`, the version
  Sign has had since its operations all carried contracts; at `^0.2` the platform refused every call.

## 0.12.0

Needs the same platform as 0.11.0. The `contracts` package is 0.10.0: Contract gains Signed Copy (Uploaded), Signed By
and Signed On (Recorded); Contract Manager and Legal may import obligations. `ui/dist` rebuilt with Ferrum-Frontend
`5e2661f`.

- **Created signed.** A create with the three fields, by a Contract Approver, Legal or an administrator, makes the
  contract Signed: its copy (the creator's own loose upload) is attached to it in the same transaction, marked signed
  elsewhere with who and when. A refused create keeps no file on any contract; one file goes on one contract; the
  three fields cannot be set later or by the system (a form). The platform's import does the rest, row by row.
- **Signed copies** (`/contracts/signed-copies`): upload many signed PDFs and download a sheet, one row per file, to
  complete and import.
- Record Signed Copy has its contract.

## 0.11.0

Needs the same platform as 0.10.0. Packages: `contracts` 0.9.0 (Contract gains Amends, Amendment No, Applied On,
Amendments and Master, an index on Amends, the action Amend It); `contracts_selling` 0.2.0 and `contracts_buying`
0.2.0 (Sales Order and Purchase Order gain the contract they are made under). `ui/dist` rebuilt with
Ferrum-Frontend `5e2661f`.

- **Amend It** (`amend_contract`) makes a draft amendment from a signed or active contract's terms, one at a time.
  Approved and signed like any contract, it is applied by the upkeep on its start day, once: the contract takes its
  value, end, renewal and notice and counts the amendment. An amendment never becomes Active, never renews,
  expires or reminds; Renew It and Terminate It are not offered on it; reports count its contract once.
- **Master agreements.** A contract may name its master (another contract, not an amendment); orders name the
  contract or master they are made under.
- Renew It's new contract keeps each clause's own wording.

## 0.10.0

Needs the same platform as 0.9.0. The `contracts` package is 0.8.0: Obligation gains Repeats Every (Months), Repeat
Until, Evidence Required, Evidence, Evidence Note, Previous and two hidden counters, with a unique key on Previous;
existing obligations repeat nothing and need no evidence. `ui/dist` rebuilt with Ferrum-Frontend `5e2661f`.

- **Obligations that repeat.** Done, or past its day, a repeating obligation makes the next one, counted from the
  first due date, until its last day or the contract's end; never for a withdrawn, terminated or expired contract.
  At most one follows each, however many saves and upkeeps run (a unique key on Previous, under the row lock).
- **Evidence before Done**, when the obligation requires it.
- Obligation owners are declared personal data (kept with the record) and handed over when someone leaves.
- The home page marks repeating obligations.

## 0.9.0

Needs the same platform as 0.8.0. The `contracts` package is 0.7.0: Contract gains Requested By, Request Note,
Withdrawn On, Withdrawal Reason and the status Withdrawn (appended; existing values keep their meaning); three
message templates. `ui/dist` rebuilt with Ferrum-Frontend `5e2661f`.

- **Requests from a form.** A form in the Forms app mapped to Contract makes a draft as the system. Such a draft no
  longer gets the system's address as its owner: it says who asked and waits. Legal and the Contract Managers are
  told as it arrives (`contracts.request_received`; Legal only for a confidential one) and see it under Requests on
  the Contracts page, apart from the drafts in the works.
- **Take It** (`take_request`): the presser owns it; the requester is told (`contracts.request_taken`).
- **Withdraw It** (`withdraw_contract`): a Draft or Approved contract ends as Withdrawn with the reason and the day;
  the requester is told (`contracts.request_withdrawn`). Nothing leads out of Withdrawn and the upkeep leaves it.
- Requested By and Request Note are erased with the requester's personal data.
- The interface's route table is in `ui/src/routes.tsx`, and a test mounts it.

## 0.8.0

Needs the same platform as 0.7.0. The `contracts` package is 0.6.0: Clause gains `wording_version` and a Versions
table; a type's clause rows gain Deviation Points and Fallback Points, the type Unlisted Points; a contract's clause
rows gain Version, Own Wording, Deviation and Points, the contract a Deviation Score; the backfill
`contract_deviation_zero` scores contracts made before at 0. `ui/dist` rebuilt with Ferrum-Frontend `5e2661f`.

- **Clause versions.** Every change of a clause's wording is kept as a numbered version with who and when (a clause
  from before keeps what it said as version 1 at its next change), and a contract row keeps the version it used.
- **Own wording.** A contract may carry its own wording for a clause: it is what the body prints and what the
  approval binds, and it is kept with the terms once out of the draft.
- **A type's playbook.** A type's clause table says what own wording and a fallback cost, and the type what any
  other clause costs; each draft save marks each row and sums the contract's Deviation Score.
- **Legal's step.** The packaged policy on Approve It asks Legal first when the score is above zero. A workspace that
  edited the policy keeps its own copy. With nobody holding Legal, such a submit is refused and nothing is kept of it.

## 0.7.0

Needs the same platform as 0.6.0. The `contracts` package is 0.5.0: Version gains `text` (empty on versions kept
before; nothing to migrate). `ui/dist` rebuilt with Ferrum-Frontend `5e2661f`. New
dependency `similar` (Apache-2.0).

- **Every version keeps its words.** A typed contract's body was frozen at each Submit It, but only the latest body's
  words were kept, on the contract. Each version now keeps its own (`text`), so earlier ones can be compared. A
  renewal's version keeps none: the page is rendered from the stored record, which does not have the new end yet.
  `body_text` stays that of the body last submitted.
- **An attached PDF is a version.** A contract with no type gets a version at each submit of a PDF it did not have
  before (by SHA-256), with its file and digest and no words.
- **Compare Versions** (`contracts.contract.compare_versions`, read only, `permission: read`): the words removed and
  added between two versions, as data, and a redline page to download. Submit It and Renew It now carry a contract.
- Withdraw Approval's label is in the Arabic and Hindi catalogs.

## 0.6.0

Needs the same platform as 0.5.0 and Sign's package at 0.2. The `contracts` package is 0.4.0. No database or interface
change; nothing to migrate.

- **Sign through the platform's gate.** Contracts no longer writes Sign's records itself. Its package declares the four
  Sign operations it uses (`sign.sign_request.create`, `.update`, `.send`, `.read`, `^0.2`), which the install screen
  lists, and it calls them with its own vault handle: each call has a receipt naming Contracts and the person it acted
  for. What a person sees is the same: the same request, the same boxes on the last page, the same follow-up. A
  workspace whose Contracts does not declare them is refused (`forbidden`) and the contract stays Approved. A
  contract sent back and sent again makes a new request. The server registers it as `hooks.app("contracts", …)`.
- **One signed copy.** Two upkeeps at once each copied the sealed PDF onto a contract. The upkeep now locks each
  contract out for signature first: the second waits, then finds it signed and leaves it.
- **Notice days and signatories are kept.** Out of its draft a contract's notice days and signatories could still be
  edited, although its body prints them and its signatories were approved. They are kept as its terms are. The
  approval digest of contracts already approved is unchanged.
- **Withdraw Approval.** An approved contract goes back to its draft, saying why, bound to no approval; changed, it is
  approved again through Submit It.
- **Approvals on any action, proven.** A workspace's policy on Send for Signature or Terminate It (Customize) makes
  the action wait for its approvers and run once they approve. Both actions now have a contract saying what they do.

## 0.5.0

Needs Ferrum 0.4.0 (apps' upkeep runs one workspace at a time, on whichever replica is free).

- **Upkeep is one workspace's.** `maintenance(k, tenant)` and `maintenance_on(k, tenant, today)` follow approvals and signatures, move terms on, mark obligations overdue and send reminders for the workspace the platform hands them; the list of workspaces and the installation check are the platform's.

No database or interface change.

## 0.4.3

Server only. Needs the same platform as 0.4.2. No interface or database change.

- **What happens today is dated on the workspace's day.** A contract terminated, an obligation done and a contract
  signed through Sign were dated on the UTC day, and the upkeep moved every workspace's contracts and obligations on
  the UTC day (started, renewed, expired, notice due, overdue, reminded). A workspace east of UTC dated the first hours
  of its day on the day before, one west of UTC its evenings on the next day. Each is on the workspace's own day now.

## 0.4.2

Needs the same platform as 0.4.1. No database change. Interface only, `ui/dist` rebuilt with Ferrum-Frontend `06bd1a2`.

- The two routes to the screens apps no longer have (`apps/:app/settings`, `x/:app/:page`) are gone.
- The interface lint has no baseline file any more. The page still starts by its own code, not `mountApp`, because it keeps 5 seconds of freshness for what it reads and `mountApp` fixes 30.

## 0.4.1

* **Whoever submitted a contract cannot approve it, however its approval is asked.** A rejected or recalled request
  leaves the contract In Review until the upkeep sends it back to its draft. Until now, in that while, another Contract
  Manager or Legal could ask Approve It directly (`POST /api/v1/Contract/{id}/actions/approve`) in their own name, and
  whoever pressed Submit It, if a Contract Approver, was no longer the one who asked: they could decide it, and the
  contract was Approved. Submit It now records who submitted it (Submitted By), and Approve It is asked only by them;
  anyone else is refused.

## 0.4.0

The approval is the platform's policy, on the contract's own action, and nothing beside it.

* **The policy is on Approve It** (package.yaml, `approvals`), a hidden action of Contract, instead of on a workflow
  of its own. Submit It runs it as whoever submitted: at the threshold or more a Contract Approver other than them
  decides under Approvals, below it the contract is approved at once (No approval step applied); while it waits the
  contract stays as it is. A workspace edits the policy in Customize. The Contract Approval workflow, and with it
  the hidden Approval Granted, are gone.
* **One way to approve.** Approve It and Send It Back, the single approver kept for a workspace whose workflow had no
  Approve transition, are gone, and so are Approved By and PDF Checked By: who decided, when and what they said is
  the approval request's record. A request recalled, or approved but refused when done, sends the contract back to
  its draft as a rejection does.
* A Contract Manager or Legal asks for the approval, as the Approve transition's roles said: Approve It's condition,
  so asking it directly is no way around Submit It (a Contract Approver who drafts nothing is refused either way, now
  as invalid rather than forbidden).
* The approval stays bound to the terms, the clauses' wording and the PDF (Approved As), checked before signature.

## 0.3.1

* **A page cannot be sent for signature, and the refusal says why.** Without a PDF service a typed contract's body is
  kept as a page (HTML). Send for Signature now reads the file and refuses anything that is not a PDF, whatever
  its content type says (a page was served as a plain download, so the earlier check by type missed it and Sign
  answered "the file is not a PDF" later). The message names the missing service, `FERRUM_PDF_URL`. The contract stays
  Approved with its page as the document, and no request is made. Approving and keeping the page work as before.

## 0.3.0

Closes the documents audit's tier-1 rows for Contracts (DC-57, 58, 63, 65, 66, 67, 69, 70, 71, 74, 75, 77).

* **A body from a contract type.** New Contract Type (template, clauses with a mandatory mark, renewal as New
  Version or New Contract); two generic types and their document templates (`contracts.services_agreement`,
  `contracts.non_disclosure`) seeded and editable. A contract of a type starts with its clauses; Submit It
  refuses one missing a mandatory clause (or its fallback), freezes the body as a kept file (Document, Document
  SHA-256) and lists it under Versions with who, when and why. Body Text keeps its words for search.
* **Clauses** take merge fields (`{{ doc.<field> }}`) filled when drafted, and a fallback clause.
* **Parties.** Signatories (name, email, role, order) and Readers as lines; Department; connector packages
  linking a contract to a customer, supplier, contact, project, opportunity, sales order, purchase order or
  employee where those are installed.
* **Approval by policy.** The package's workflow Contract Approval: Submit It takes `Approve`, whose default
  policy asks a Contract Approver (not the submitter) at the threshold or more; its completion runs the hidden
  action Approval Granted, which binds the approval as before. Rejected or recalled, upkeep sends it back to its
  draft with the reason. Without an `Approve` transition, the single approver as before.
* **Signature** goes to the signatories in their order, boxes on the signature page; Record Signed Copy records
  one signed elsewhere (Signed Elsewhere, Signed Elsewhere By).
* **Term.** Renewal Notice On (computed), Renew It (Previous, Renewed By), reminders once each with three
  message templates and Contract Settings' Reminder Days (14); upkeep locks the rows it moves.
* **Obligations** have a kind (Obligation, Milestone) and a side (Us, Counterparty).
* **Reports**: Contracts by State, Contracts Ending or Renewing, Obligations Due, Days from Draft to Signed.
* **Confidential** contracts read by their owner, readers and the new Legal role; Contract Manager may import.
  Existing contracts are marked not confidential by a backfill.

## 0.2.2

Rebuilt with Ferrum-Frontend 9e7190c, the design system as tuned after the landed build was reviewed. The left menu's icons are chosen so that none repeats on more than three rows and each fits its row; their drawings load beside the first page instead of inside it, so the page starts lighter; a row that scrolls sideways fades at the edge where there is more, in every browser and with reduced motion; a printed record leaves out empty fields and keeps its totals with the table; menus and popovers sit inside the page's landmarks for assistive technology; a selection bar folds what does not fit into More on a narrow screen. Nothing else changes.

## 0.2.1

The interface follows the upgraded design system, rebuilt with Ferrum-Frontend 76c4fad. Text uses the kit's type roles (nothing under 12px) and controls its height tokens; loading shows skeletons shaped like what is coming; empty, no matches, denied, offline and failed are told apart; status colours come from stored state ids. The interface check now runs the UI lint against an empty baseline. The home is rebuilt on the kit's work-home pattern: one page title, the main action as a button, queues with their counts, status at its natural width; its other own pages follow the same anatomy.

## 0.2.0

An approval is bound to the exact wording and PDF it was given (Ferrum's closure review, FEO-038). Approving a contract records Approved As: the SHA-256 of its terms, each clause's wording as drafted and its PDF as stored. A contract that has a PDF is approved only by someone who says they read it against the clauses (The PDF Says What The Clauses Say), named as PDF Checked By; one approved below the threshold names no one. It goes for signature only while its digest is still the one approved, and the request Sign sends names it. Terms were already kept once a contract left its draft.

## 0.1.17

Rebuilt with Ferrum-Frontend 43d7779: the names of its models, fields and manifest in Arabic and Hindi (92 each in ui/src/locales/names, which the platform serves to every page of the workspace, so a record's labels, the launcher and the bar read in the person's language), and the sentences its pages still showed in English (split around a link or a figure, built in code from a template or word by word) whole and translated (11 words each in ui/src/locales). Translated by the model, to be reviewed by native speakers.

## 0.1.16

The assistant knows what its records mean in its pages (contributes.shell.assistant): their states, what counts and where figures come from, with questions it suggests asking there.

## 0.1.15

Rebuilt with Ferrum-Frontend 389b2af: its own words carry built-in Arabic and Hindi (10 words each, ui/src/locales, translated by the model and to be reviewed by native speakers), fetched for the page's language only. The labels it keeps in objects, its dialogs, its page titles and the words it keeps in variables go through t() as well, and the names and sizes it shows as they are keep their order right to left. Its pages are drawn once their words are in, and its entry carries only the parts of the kit it uses.

## 0.1.14

Rebuilt with Ferrum-Frontend 1f5981d: an action's link, code or token shown once is kept in a dialog to copy, and on a page that reads right to left, English left untranslated keeps its own order. Its own words go through the kit's t() (9 places), so a workspace's own words for its language reach them, and Admin, Interface words lists them under it (dist/words.json).

## 0.1.13

Rebuilt with Ferrum-Frontend 8a1c2e7: a workspace's own words for its interface (Admin, Interface words) reach its pages as they load; an attachment field that holds a picture shows it; and a value another record already has is said so, where the form said the record had been changed by someone else.

## 0.1.12

Rebuilt with Ferrum-Frontend 9d80f4f: right to left, its pages mirror as they read (icons that point along the line, margins and alignment by the line's start and end, arrow keys along it), and the records pages' words are in Arabic and Hindi.

## 0.1.11

Rebuilt with Ferrum-Frontend 204b713: a new record's box whose default is 1 shows ticked, as it is saved.

## 0.1.10

Rebuilt with Ferrum-Frontend 6cfda39: an action's dialog says every refusal, the errors on what the action made (another record's rows) among them, and an action with parameters and a confirmation asks once.

## 0.1.9

Rebuilt with Ferrum-Frontend b39fffb: its pages show times on a person's own clock when they chose one on their Account page, while today and due dates stay on the workspace's day.

## 0.1.8

Rebuilt with Ferrum-Frontend d350579: its pages show times on the workspace's clock, naming the zone when it is not the browser's, a draft numbered on submit is headed as a draft, and a record of an app that is not installed says so.

## 0.1.7

Rebuilt with Ferrum-Frontend 20d08e5: a record page reads an empty number or check as the server does, so an action whose condition needs one shows, and a workspace's settings open as their one record.

## 0.1.6

Rebuilt with Ferrum-Frontend ae13c69: in a workflow state that names what may change, the other fields show read-only, and the fields the state needs show required.

## 0.1.5

Personal-data requests find the contracts a person is the counterparty of, by email or name; they are kept when erasure is asked, as contract records, and the answer says why (Ferrum's FERRUM-PRIVACY-002).

## 0.1.4

Rebuilt with Ferrum-Frontend daeadda: after an action runs, a record page shows what the action said it did rather than only that it is done.

## 0.1.3

From the browser walk of a contract through Sign.

- A signed contract keeps a copy of the sealed PDF attached to itself. It linked Sign's own, which
  is kept with Sign's audit and read only by who may read Sign's records, so an approver who could
  read the contract was refused its signed document ("not permitted to read signevent").
- Rebuilt with Ferrum-Frontend 355dfca.

## 0.1.2

Rebuilt with Ferrum-Frontend 89b7cc7: a field's label names its control for assistive technology, and a record whose title is a link shows that record's title, not its id.

## 0.1.1

From a browser walk of a contract to its signature.

- Send for Signature is offered only for a contract with its PDF, which is part of its terms and attached before it is submitted, as the field now says: an approved contract without one was offered it and then refused.

## 0.1.0

Contract lifecycle management (FERRUM-ECOSYSTEM-008).

- A clause library approved by Contract Approvers; contracts keep each clause's wording as drafted.
- Approval above a threshold by someone other than the owner; contracts sent back saying why;
  terms kept once out of the draft.
- Signature through Sign, the counterparty first, followed to its signature or back to approved.
- Activation from the start, renewal or expiry at the end, notice before renewal, termination.
- Obligations, overdue when late.
- Its own interface at `/contracts/`.
