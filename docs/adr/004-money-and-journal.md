# ADR-004: Payments, journal and cash shifts
Status: accepted as a reversible default, 2026-12-28 (engineering decision; the points under "To confirm" are the owner's and an accountant's).

## Decision
**Every posted document writes one journal entry in its own transaction.** `modules/accounting::post` is the only writer. It refuses an entry whose debits and credits differ, a second entry for the same document, and a date in closed books. Entries are never changed or deleted; a manual entry is corrected by its reversal.

**Accounts are a fixed list in code**, like permissions. The software decides what each document posts, so a tenant can't break a posting by editing accounts. Custom accounts can be added later without changing old entries.

**A customer's or supplier's balance is the sum of their journal lines**, so a ledger and the books can't disagree. An advance is a negative balance.

| Document | Debit | Credit |
|---|---|---|
| Sale | receivable; cost of goods | sales, GST output; stock |
| Customer return | sales, GST output; stock | receivable; cost of goods |
| Money in, out | cash or bank | receivable or payable (the reverse for money out) |
| Goods receipt | stock | goods not invoiced |
| Supplier invoice | goods not invoiced, GST input | payable |
| Return to supplier | payable | stock, GST input |
| Opening stock; correction | stock | opening balance; stock differences |
| Transfer sent; received; lost | goods in transit; stock; stock differences | stock; goods in transit; goods in transit |

**Allocations** say which document a payment settles. A payment may leave part unallocated. A document can't get more than is open on it, and a payment can't give more than it has.

**Cash changes hands only in someone's open shift.** Closing compares the count with what the shift should hold, books the difference, and someone else approves it.

**Online payments start as pending** and count for nothing until the provider's signed message says they were captured, with the same amount and currency. Each message is applied once. No provider has been chosen: the only adapter is a sandbox for tests, which is off unless `GATEWAY_SANDBOX_SECRET` is set and always off in production.

## To confirm
- Entries carry the day of posting, also for a supplier invoice with an earlier date (an accountant).
- GST on purchases counts as claimable, so it isn't part of the stock's cost (an accountant).
- Transfers between branches carry no GST. Branches with different GST registrations may need a tax invoice (a tax professional).
- Credit limits apply to a customer in all branches together (the owner).
- Which payment provider to use (the owner).
