# Configuration

## Scope
Effective tax and classification versions, print templates, modes, thresholds and feature flags.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Validated configuration and effectivity; no retrospective changes.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md.

## Implemented
Company profile (`src/modules/tenants/company.rs`, page "Company"): name, legal name, address, contact, logo, GSTIN, PAN, registration number and a note for the end of each invoice. Who manages branches changes it, and each change is audited with the values before and after.
- A sale copies the profile into `sales.seller`, so a later change never alters an invoice. Sales from before the profile show the organization's name as before.
- The GSTIN is used by branches without their own. A branch's own address, phone, GSTIN and drug licence stay under "Branches".
- Only the shape of tax numbers is checked, never whether they are registered.
- Logos are PNG or JPG, checked by content, encrypted like other files and shown to members only. Earlier logos stay for old invoices.

To confirm with an accountant: which of these an invoice must show, and whether it must split GST into CGST and SGST or IGST. Today it shows one GST amount for each rate, and there is no composition scheme. Also whether an invoice needs the place of supply, copies marked for the buyer and the transporter, or another title when nothing on it is taxed.

Printing is described in sales.md. Paper is chosen on each computer, not here.

Not built: a designer for print templates, effective dates, feature flags; the logo in the online shop, emails and exports.
