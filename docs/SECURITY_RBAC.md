# Security and RBAC
Deny by default; enforce server-side and frontend affordances. Platform admin is not automatically allowed patient details. Role permissions combine action, tenant, branch, warehouse and document ownership. Explicit approval separation for high-risk adjustments/refunds/discounts; no self-approval where required.

| Role | Typical scope |
|---|---|
| Platform admin | Tenant provisioning, licensing, audited support |
| Tenant admin | Organization config, memberships, branches, roles |
| Branch manager | Branch operations, policy-limited approval |
| Pharmacist | Prescription verification and dispensing; clinical only as required |
| Cashier | POS, own counter/shift, allowed refunds and discount thresholds |
| Storekeeper | Receiving, counts, stock movements, transfer dispatch/receipt |
| Purchase manager | Supplier and PO/invoice workflows, price access |
| Accountant | Financial postings, supplier/customer ledger, reconciliation |
| Ward staff | Ask for goods of a ward |
| Auditor | Read-only scoped evidence, export only if separately granted |
| Compliance owner | Signs the compliance gate off and sets rules for scheduled medicines (ADR-005); sees registers |

Permission keys: medicines.view/create/update, inventory.view/count/adjust/approve, purchase.create/approve/post, sales.create/post/return/cancel, sales.discount.override, payments.collect/refund/approve, finance.cost.view, prescriptions.view/verify/dispense, ward.request/issue, reports.view/export, users.manage, branches.manage, audit.view, compliance.approve, integration.manage. Check individual record scope, not just endpoint.
A hospital's system is not a user: it signs each request with its own secret and reaches one branch (ADR-007).
A platform administrator is made by the console command `platform:admin`, needs two-factor sign-in, and sees counts of a tenant, never its records. Support staff get in only through a membership that the tenant gives and that ends on a day (ADR-008).
The online shop is open to anyone: it shows no stock levels, is rate limited, and an order is read only with the random key its customer holds.
The assistant (ADR-009) acts for the person who asks and has no rights of its own. Documents leave the server only after its operator and the tenant's administrator both turned that on. Each sending is audited without its content.
The application's own database account can only add to the audit trail, the stock ledger and the journal (ADR-011). The API believes a client's address only from a proxy named in `TRUSTED_PROXIES`.
Authentication: secure password hashing, MFA for privileged users where supported, rate limits, session expiry/revocation, CSRF for cookie auth, TLS. Validate file signatures, sizes and filenames; safe object storage; no public patient documents. Encrypt backups; minimize PHI and PII; redact logs; do not log secrets, prescriptions or full payment credentials. Audit actor, purpose, target, action, safe before/after diff, result, timestamp and request ID. Test horizontal/vertical escalation, cross-tenant leakage, IDOR, export and background-job isolation.
