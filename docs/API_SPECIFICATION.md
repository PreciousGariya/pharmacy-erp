# API contract (proposed)
Versioned /api/v1; JSON; session or secure token as verified in Phase 0. Tenant/branch context from membership. Cursor or bounded page pagination, allowlisted sort/filter, decimal strings on wire, ISO timestamps with timezone policy. Implemented routes are listed first; the rest are proposals.

## Implemented
`401` means no session, `403` no permission, `404` missing or another tenant's record, `409` conflict, `423` enter the password again. A `POST`, `PUT`, `PATCH` or `DELETE` needs the `XSRF-TOKEN` cookie's value in an `X-XSRF-TOKEN` header.

| Method | Route | Permission | Purpose |
|---|---|---|---|
| GET | /ready | anyone | 204, or 503 while the database is away |
| GET | /csrf-cookie | guest | Sets the session and CSRF cookies |
| POST | /auth/login | guest | 204, or `{"two_factor": true}` when a code is still needed |
| POST | /auth/two-factor-challenge | guest | Authenticator or recovery code |
| POST | /auth/forgot-password, /auth/reset-password | guest | Same answer for known and unknown addresses |
| POST | /auth/logout, /auth/confirm-password | signed in | |
| GET | /me | signed in | User, tenants, and the current tenant, branch and permissions |
| PUT | /me/context | signed in | Choose tenant and branch |
| GET/POST/DELETE | /me/two-factor | signed in, password entered in the last 15 minutes | Show, start, turn off |
| POST | /me/two-factor/confirm, /me/two-factor/recovery-codes | same | First code; replace recovery codes |
| GET, PUT | /company | branches.manage for the whole organization | Name, legal name, address, contact, GSTIN, PAN, registration number, invoice note, `logo_id`. PUT replaces all but the logo |
| POST, DELETE | /company/logo | same | Form upload `logo`, PNG or JPG up to 1 MB |
| GET | /company/logos/{id} | member | The picture, also of an earlier logo |
| GET | /branches | member | Branches the member may see |
| POST, PATCH | /branches, /branches/{id} | branches.manage | |
| GET/POST, PATCH | /members, /members/{id} | users.manage | Pages with `after` |
| GET/POST, PATCH | /roles, /roles/{id} | users.manage | |
| GET | /audit-events | audit.view | Pages with `before` |
| GET/POST, GET/PUT | /medicines, /medicines/{id} | medicines.view, .create, .update | `search` matches name, salt, SKU and barcode |
| POST | /medicines/import-preview | medicines.create | Form upload `file`, CSV. `{count, unclassified, sample, problem_count, problems: [{line, column, message}]}`; saves nothing |
| POST | /medicines/imports 🔑 | medicines.create | The same file again. Adds all of it or nothing |
| GET/POST | /medicines/{id}/batches | medicines.view; inventory.adjust | |
| PATCH | /batches/{id} | inventory.approve | Block, recall, set the price |
| GET/POST, PATCH | /locations, /locations/{id} | inventory.view; .approve | |
| GET | /inventory/balances, /inventory/movements | inventory.view | Costs only with finance.cost.view |
| GET | /inventory/reconciliation | inventory.approve in every branch | Always empty, or the ledger is wrong |
| POST | /inventory/moves | inventory.adjust | Between locations and states |
| GET/POST | /inventory/adjustments | inventory.view; .adjust, or .count for a count | Opening stock, corrections, counts |
| GET | /inventory/adjustments/{id}/lines | inventory.view | Every line. The list above has the first 20 and `line_count` |
| POST | /inventory/opening-stock/import-preview?location_id= | inventory.adjust | Form upload `file`, CSV. `{count, value, expired, sample, problem_count, problems}`; saves nothing |
| POST | /inventory/opening-stock/imports?location_id= 🔑 | inventory.adjust | The same file again. Submits all of it as one adjustment, or nothing |
| POST | /inventory/adjustments/{id}/decision | inventory.approve | `{approve}`; not by the person who asked |
| GET/POST, PUT | /suppliers, /suppliers/{id} | any purchase permission or payments.approve; purchase.create | |
| GET/POST | /purchase-orders 🔑 | as suppliers; purchase.create | |
| POST | /purchase-orders/{id}/decision | purchase.approve | `{status}`; not by the person who ordered |
| GET/POST | /goods-receipts 🔑 | as suppliers; purchase.post | Saves a draft |
| POST | /goods-receipts/{id}/decision | purchase.post | `{post}`; stock arrives once |
| GET/POST | /purchase-invoices | purchase.create or finance.cost.view; purchase.create | Matches receipts; moves no stock |
| GET/POST | /purchase-returns 🔑 | as invoices; purchase.approve | |
| GET/POST | /transfers 🔑, /transfers/senders | inventory.view; .adjust | |
| POST | /transfers/{id}/decision, /close | inventory.approve | Sending branch |
| POST | /transfers/{id}/dispatch | inventory.adjust | Sending branch |
| POST | /transfers/{id}/receipts 🔑 | inventory.adjust | Receiving branch, in parts |
| GET/POST | /prescriptions 🔑 | prescriptions.view; .dispense | |
| POST | /prescriptions/{id}/decision | prescriptions.verify | `{verify}` |
| POST | /sales/quote | sales.create | Prices a cart; each line says why it can't be sold |
| GET/POST | /sales 🔑, GET /sales/{id} | any sales permission, payments.refund or .approve; sales.post | The checkout sends `expected_total`; another total is a `409`. Each of `returns` has its `items`, for the credit note |
| POST | /sales/{id}/returns 🔑 | sales.return | To quarantine or damaged |
| GET/POST, DELETE | /held-sales 🔑, /held-sales/{id} | sales.create | |
| GET/POST, PUT | /customers, /customers/{id} | any sales permission or payments.approve; sales.create | A credit limit needs payments.approve |
| GET | /customers/{id}/ledger, /suppliers/{id}/ledger | payments.collect or .approve; payments.approve | Balance and entries |
| GET/POST | /payments 🔑 | payments.approve; from a customer .collect, to a customer .refund, suppliers .approve | `{direction, customer_id or supplier_id, tender, allocations}` |
| POST | /payments/{id}/allocations 🔑 | payments.collect or .approve | Settles a document with an advance |
| GET | /open-documents | payments.collect or .approve | Unpaid sales of a customer or invoices of a supplier |
| POST | /sale-returns/{id}/refunds 🔑 | payments.refund | Never more than was paid |
| POST | /payments/online 🔑 | payments.collect | Pending until the provider confirms it. Sandbox only |
| POST | /payment-webhooks/{provider} | the provider's signature | `x-signature`: HMAC-SHA256 of the body. The sandbox is a `404` in production |
| GET/POST | /cash-shifts, /cash-shifts/close, /cash-shifts/movements 🔑 | any payments permission | One's own drawer |
| POST | /cash-shifts/{id}/approval | payments.approve | Not one's own |
| GET/POST | /journal-entries 🔑, /journal-entries/{id}/reversal | payments.approve | |
| GET | /accounting/trial-balance | payments.approve | `from`, `to` |
| PUT | /accounting/closed-through | payments.approve in every branch | |
| POST | /prescriptions/{id}/scans | prescriptions.dispense | Multipart field `scan`: PDF, JPG or PNG up to 4 MB |
| GET | /prescription-scans/{id} | prescriptions.view | Audited |
| GET | /compliance | compliance.approve, branches.manage, prescriptions.verify or audit.view | How the branch stands |
| POST | /compliance/licences, /compliance/licences/{id}/withdrawal | compliance.approve or branches.manage | |
| POST | /compliance/signoffs, /compliance/signoffs/{id}/withdrawal, /compliance/policies | compliance.approve | |
| GET | /compliance/register | prescriptions.view | `from`, `to`, `before`; audited |
| GET | /recalls, /recalls/{id} | inventory.view | Buyers' names only for those who sell or see prescriptions |
| POST | /recalls/{id}/actions, /recalls/{id}/close | inventory.adjust, .approve or prescriptions.verify; inventory.approve | A recall opens with `PATCH /batches/{id}` |
| GET | /expiry, /low-stock | inventory.view | `within` days |
| GET | /alerts | member | Counts for the user's own permissions |
| GET | /reports | member | The reports the user may open |
| GET | /reports/{report} | reports.view, and more by report (ADR-006) | `from`, `to`, `all_branches`. Up to 1,000 rows, with totals over all |
| 🔑 POST | /reports/{report}/exports | the same and reports.export | `csv` or `xlsx`; a worker makes it |
| GET | /report-exports, /report-exports/{id} | the person who asked | List and file, for 7 days |
| POST | /integrations/hmis/events | a hospital's signature (ADR-007) | `event_id`, `type`, `data`. The same message again gets the first answer |
| GET | /integrations/hmis/feed | a hospital's signature | `after`: charges and reversals, numbered without gaps |
| GET, POST | /integrations | integration.manage; reading also prescriptions.verify | The answer to `POST` holds the secret, once |
| POST | /integrations/{id}/secret, /integrations/{id}/revocation | integration.manage | |
| GET, PUT | /integrations/{id}/medicines | reading as above; prescriptions.verify | What a hospital's code means |
| GET | /encounters | prescriptions.view | `search`, `status`, `before` |
| GET, POST, PUT | /wards, /wards/{id} | ward.request or .issue; ward.issue | |
| GET, 🔑 POST | /ward-requests | ward.request or .issue; ward.request | |
| POST | /ward-requests/{id}/decision | ward.issue, not who asked | Lines to issue, or none and a reason |
| 🔑 POST | /ward-requests/{id}/returns | ward.issue | To quarantine or damaged |
| GET, PUT | /medicines/{id}/wholesale-prices | medicines.view; medicines.update | |
| GET, PUT | /assistant | any member; integration.manage | Provider, and which jobs are on |
| POST | /assistant/invoice-readings | purchase.post | `document`. Proposes the fields of a receipt, saves nothing. 10 a minute for all three |
| POST | /assistant/prescription-readings | prescriptions.dispense | `document`. Proposes the fields of a prescription, saves nothing |
| POST | /assistant/report-questions | whoever has a report | `question`. Gives a report and dates, never figures |
| GET, POST, PUT | /platform/plans, /platform/plans/{id} | platform administrator with two-factor sign-in | |
| GET, POST, PUT | /platform/tenants, /platform/tenants/{id} | as above | Counts, plan, status. `POST` also makes the first administrator |
| GET | /shops/{name} | anyone, 60 a minute | `search`, `offset`. Prices and "in stock", never how much |
| POST | /shops/{name}/orders | anyone, 5 a minute | `token`, `name`, `phone`, `items`. The same token again gives the same order |
| POST | /shop-orders/status, /shop-orders/cancellation | whoever has the token | |
| GET, PUT | /online-shop, /online-shop/medicines/{id} | branches.manage opens the shop; medicines.update publishes | The branch's shop; `published` |
| GET | /online-orders | sales.post | `waiting`, `before` |
| POST | /online-orders/{id}/decision | sales.post | `accept`, or a `reason`. Accepting reserves stock |

🔑 The `POST` needs an `Idempotency-Key` header of 8 to 100 characters. The same request with the same key returns the first result; a different one is a `409`. A command that failed frees its key. All branch documents use the branch chosen with `/me/context`.

## Conventions
Post commands accept Idempotency-Key and request fingerprint; use 409 for conflict/stock/state, 422 validation, 403 forbidden, 404 not visible or missing, 429 throttled, 503 unavailable. Generic safe error body: {code,message,field_errors,request_id}. No raw SQL/stack traces.
Example checkout: customer_id optional, branch_id validated, prescription_id if needed, items [{medicine_id, unit_id, quantity, requested_batch_id?}], discount request, payments [{mode,amount,provider_reference?}]. Server recomputes all amounts, returns invoice_id, status, totals, allocations and outstanding. External pending payments cannot be represented as captured. Return API references sale item and original allocation. Document upload limits and content validation; signed expiring access. OpenAPI generated and tested once framework selected.
