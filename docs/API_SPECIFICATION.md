# API contract (proposed)
Versioned /api/v1; JSON; session or secure token as verified in Phase 0. Tenant/branch context from membership. Cursor or bounded page pagination, allowlisted sort/filter, decimal strings on wire, ISO timestamps with timezone policy. No API routes are implemented.
| Method | Route | Purpose |
|---|---|---|
| POST | /auth/login, /auth/logout | Session lifecycle |
| GET | /me, /branches | Authorized context |
| GET/POST | /medicines | Search/create |
| GET/PATCH | /medicines/{id} | Read/update master |
| GET | /medicines/{id}/batches | Eligible and authorized lots |
| GET | /inventory/balances, /inventory/movements | Scoped stock |
| POST | /inventory/counts, /inventory/counts/{id}/post | Count and approve adjustment |
| POST | /purchase-orders, /purchase-orders/{id}/approve | Order |
| POST | /goods-receipts, /goods-receipts/{id}/post | Receive once |
| POST | /purchase-invoices, /purchase-invoices/{id}/post | Invoice matching |
| POST | /purchase-returns | Linked return |
| POST | /transfers, /transfers/{id}/dispatch, /transfers/{id}/receive | Transfer state transitions |
| POST | /sales/quote, /sales/hold, /sales/{id}/post | Price/hold/checkout |
| POST | /sales/{id}/returns | Linked return |
| GET | /sales/{id}/invoice | Authorized receipt |
| POST | /payments, /payments/{id}/allocate, /refunds | Payment and allocation |
| POST | /payment-webhooks/{provider} | Signature authenticated provider event |
| POST | /prescriptions, /prescriptions/{id}/verify | Verification |
| GET | /expiry, /recalls | Operational alerts |
| GET | /reports/{report_key} | Allowlisted report |
| POST | /exports | Background scoped export |
| GET | /exports/{id} | Status and protected download |
| POST | /integrations/hmis/events | Authenticated event receiver |

Post commands accept Idempotency-Key and request fingerprint; use 409 for conflict/stock/state, 422 validation, 403 forbidden, 404 not visible or missing, 429 throttled, 503 unavailable. Generic safe error body: {code,message,field_errors,request_id}. No raw SQL/stack traces.
Example checkout: customer_id optional, branch_id validated, prescription_id if needed, items [{medicine_id, unit_id, quantity, requested_batch_id?}], discount request, payments [{mode,amount,provider_reference?}]. Server recomputes all amounts, returns invoice_id, status, totals, allocations and outstanding. External pending payments cannot be represented as captured. Return API references sale item and original allocation. Document upload limits and content validation; signed expiring access. OpenAPI generated and tested once framework selected.
