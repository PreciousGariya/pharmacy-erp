# Sale lifecycle

## Scope
Estimate/draft, atomic posting, invoice sequence, historical snapshots, return/reversal and quality disposition.

## Implementation checklist
- Inspect shared domain services; define scoped entities, validation and use cases.
- Add reviewed migrations and indexes if needed, repository implementation, transaction and APIs.
- Enforce action-level RBAC and tenant/branch scope on API, queries and jobs.
- Build functional Vue screens and workflows; handle loading, empty, error and permissions.
- Include audit events and safe failure handling; update API docs and handoff.

## Acceptance
Quantity and refund limits; no hard deletion of posted docs.

Refer to ../BUSINESS_RULES.md, ../DATABASE_DESIGN.md, ../SECURITY_RBAC.md and ../TESTING.md. 

## Implemented
Pricing (`cart`), checkout, holds, receipt and returns (`src/modules/sales`). A cart line sold from two batches becomes two sale lines, each with its own price, tax and cost. The seller’s details are copied to the sale.

Not built: Cancelling is a return of everything. There is no time limit on returns: the owner must set one. The receipt says “Trial receipt, not a tax invoice” until compliance is signed off.

Phase 08: `src/modules/sales/wholesale.rs` holds wholesale prices by quantity. An invoice keeps its buyer's details and the day it is due.

## Printing
`SalePaper.vue` and `lib/paper.ts` show a sale as it prints: a receipt on an 80 or 58 mm roll, an invoice on A4 or sideways A5, and a credit note for each return, on any of them. Nothing is calculated again: amounts, tax and the seller's and buyer's details are those stored with the sale. Only what each GST rate comes to is added up from its lines.
- The paper is chosen beside the document and remembered in that browser, because it belongs to the printer.
- A roll is one page as long as its contents. Sheets repeat the table's headings and carry the number and "page 1 of 2".
- The point of sale prints the last sale with "Print" or F4, without leaving the page.
- A branch that isn't signed off prints "Trial …, not a tax …" on all three.

To confirm with an accountant: the fields and titles (settings.md). Printed only to PDF from Chrome so far, never on a receipt printer. Not built: printing without the browser's print window, a cash drawer signal, printed quotations and supplier documents.
