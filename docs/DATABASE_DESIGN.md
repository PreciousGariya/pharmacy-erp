# Logical database design
Implemented so far: tenants, branches, users, tenant_memberships, roles, role_permissions, user_roles and audit_events (Phase 01); medicines to stock_adjustment_lines (Phase 02); idempotency_keys to transfer_receipts (Phase 03); prescriptions to payment_allocations (Phase 04); customers, cash_shifts, cash_movements, journal_entries, journal_lines and payment_events (Phase 05, where accounts are a list in code and refunds are payments out); licences, compliance_signoffs, schedule_policies, prescription_scans, recalls and recall_actions (Phase 06, where the register is a query over sales and disposals are stock_adjustments); report_exports (Phase 07; reports themselves are queries over posted data); integrations, integration_medicines, integration_events, encounters, integration_outbox, integration_outbox_heads, wards, ward_requests, ward_request_items, ward_movements and wholesale_prices (Phase 08); plans, subscriptions, shops, catalogue_items, online_orders and online_order_items (Phase 09); assistant_settings (Phase 10); company_logos and company_profiles (after Phase 10). The migrations in database/migrations/ are the exact definition and differ from the table below where they had to: packs and barcodes are `medicine_units`, warehouses are `locations`, counts are `stock_adjustments`, sale allocations are `sale_items` (one for each batch) with their stock movements, and stock on the way is `transfer_lots`. The rest is a proposed model. All tenant-owned entities carry tenant_id, timestamps and actor where relevant. Use composite foreign keys for scope and indexes based on explain plans. Use immutable posted rows and linked reversals. Opaque IDs or BIGINT internal IDs based on chosen framework; identifiers exposed externally must not bypass authorization.

| Table | Essential fields / constraints |
|---|---|
| tenants | id, name, slug unique, state, mode, timezone |
| branches | tenant_id, code unique in tenant, address, tax profile, licence profile |
| warehouses, locations | tenant_id, branch_id, code, type, parent/location |
| users, tenant_memberships | identities (with encrypted two-factor credentials) and membership state |
| roles, role_permissions, user_roles | tenant-defined roles; permission keys, defined in code; assignments, where `branch_id` NULL means every branch (ADR-002) |
| medicine_categories, manufacturers, salts | normalized names and status |
| medicines | SKU unique tenant, brand, generic, form, classification, prescription_required, HSN, tax_rate_id, base_unit, active |
| medicine_compositions | medicine_id, salt_id, strength amount, strength unit |
| units, medicine_units, barcodes | pack conversion numerator/denominator, barcode scoped unique, saleable flag |
| medicine_batches | medicine_id, batch_no, manufacturer, MFG, expiry raw + normalized cutoff, MRP, status; stable batch identity scoped to medicine |
| stock_balances | batch_id, warehouse_id, location_id, bucket, quantity_base; unique tuple; non-negative constraints |
| stock_movements | batch/location/bucket, signed qty, event kind, reference type/id, actor, reversal_of; unique source line/event |
| cost_layers | receipt line, remaining quantity, cost per base unit, currency |
| stock_reservations | sale/order line, batch/location, qty, expiry, state |
| inventory_counts, count_lines | scope, expected, counted, variance, approval |
| suppliers, supplier_licenses | identity, GSTIN, licence, credit, contacts |
| purchase_orders, purchase_order_items | quantities, terms, approval, receiving state |
| goods_receipts, goods_receipt_items | received qty, bonus qty, batch, date, QC, source PO |
| purchase_invoices, purchase_invoice_items | supplier invoice, tax/discount/price snapshot, received reference, posting status |
| purchase_returns, purchase_return_items | original receipt/invoice link, actual returned qty, credit/debit reference |
| transfers, transfer_items | from/to, state, qty, batch, in-transit balance |
| customers | optional UHID link, contact, consent flags, terms |
| prescriptions, prescription_items | external ref, prescriber, upload ref, prescribed dosage/qty as recorded, validation state |
| dispensing_records | sale item, prescription line, pharmacist, dispensed lot/quantity |
| sales, sale_items, sale_allocations | branch invoice sequence, status, price/tax snapshots, conversion, qty; allocations per lot/cost layer |
| sale_returns, sale_return_items | original item/allocation, qty, tax reversal, QC disposition |
| payment_transactions | direction, payer/payee reference, mode, status, amount, currency, external provider reference unique per provider, idempotency |
| payment_allocations | payment_id, payable/receivable document ref, amount; validated total |
| refunds | original payment, related return, amount, provider state, unique idempotency |
| cash_shifts, cash_movements | counter, cashier, open/close, counted, variance, approval |
| accounts, journal_entries, journal_lines | chart, posting reference unique, balanced debits/credits; scoped financial periods |
| expiry_cases, recalls, disposal_records | affected batches, actions, disposition, approvals |
| licences, compliance_registers | branch, type, effective features, required fields, controlled access |
| tax_rates, invoice_sequences, settings | effective dates, rule/version, branch scope |
| audit_events, idempotency_keys, outbox_events | append-only actor/action/target, request fingerprint, retry state |
| integration_mappings, attachments | tenant/external system/key unique, scoped object reference |

## Indexes and invariants
- Medicines tenant+SKU/name/barcode; search strategy tested with realistic catalogue size.
- Stock balance unique tenant+warehouse+location+batch+bucket; FEFO query joins eligible expiry/status and available qty; movement indexes on tenant+batch+time and source ref.
- Documents tenant+branch+financial_series+invoice_no unique; supplier invoice dedup per tenant/supplier/relevant fiscal period.
- Payments unique provider+external_ref (nullable handled), command idempotency tenant+actor/operation+key. Report dates indexed by tenant/branch.
- Amounts decimal (e.g. DECIMAL(19,4) storage, final currency rounding policy); count base units integer where valid; divisible goods explicit precision. Store tax rate and conversion snapshots.
- Migrate in dependency order: platform/tenant -> access -> masters -> stock -> procurement -> sales -> payments -> clinical/compliance -> reports/integrations. Backfill before tightening constraints. Use test DB and synthetic seed only.
