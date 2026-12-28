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
| Auditor | Read-only scoped evidence, export only if separately granted |

Permission keys: medicines.view/create/update, inventory.view/count/adjust/approve, purchase.create/approve/post, sales.create/post/return/cancel, sales.discount.override, payments.collect/refund/approve, finance.cost.view, prescriptions.view/verify/dispense, reports.view/export, users.manage, branches.manage, audit.view, integration.manage. Check individual record scope, not just endpoint.
Authentication: secure password hashing, MFA for privileged users where supported, rate limits, session expiry/revocation, CSRF for cookie auth, TLS. Validate file signatures, sizes and filenames; safe object storage; no public patient documents. Encrypt backups; minimize PHI and PII; redact logs; do not log secrets, prescriptions or full payment credentials. Audit actor, purpose, target, action, safe before/after diff, result, timestamp and request ID. Test horizontal/vertical escalation, cross-tenant leakage, IDOR, export and background-job isolation.
