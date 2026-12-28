# ADR-003: Stock ledger, quantities and money
Status: accepted as a reversible default, 2026-12-28 (engineering decision; the points under "To confirm" are the owner's).

## Decision
**Quantities are whole base units** (`BIGINT`), such as tablets. A pack is a unit that holds a whole number of them, so 2 strips of 10 and 3 tablets are exactly 23. A liquid uses its smallest measured unit, such as 1 ml. The base unit can't change once a medicine has batches.

**Four tables hold stock, and only `modules/inventory` writes them.**
- `stock_movements`: append-only. A unique key accepts each document line once, whatever the code above it does.
- `stock_balances`: the sum of the movements per location, batch and state. A CHECK keeps it from going below zero.
- `cost_layers`: what each receipt cost per base unit, and how much of it is left. Stock leaves oldest cost first within its batch.
- `stock_reservations`: stock kept for a document until a time. An expired one holds nothing, so nothing has to clean it up in time.

`GET /inventory/reconciliation` adds them up again. It must always be empty, and every stock test ends by checking that.

**States** are `saleable`, `quarantine` and `damaged`. Expired is not a state: a date decides it, so no job has to run on time. A batch that is `blocked` or `recalled` can't be sold in any branch.

**Locking.** A posting first locks its medicines in ID order. Postings of the same medicine wait for each other and can't deadlock. Connections use READ COMMITTED, because MySQL's default isolation shows a waiting transaction the data from before its wait.

**Sale order** is first expiry, then batch ID, then location ID. It leaves out expired, blocked, recalled, non-saleable and reserved stock and inactive locations.

**Approval.** Opening stock, corrections and counts change stock only when a second person approves. Returning quarantined stock to sale needs `inventory.approve`. A count applies the difference it found, so sales between the count and its approval still count.

**Money** is `DECIMAL(19,4)`, unit costs `DECIMAL(19,6)`. Amounts round to 2 decimals, halves away from zero, once per document line.

## To confirm
- A printed expiry without a day lasts to the end of its month (a pharmacist).
- One person can't approve their own stock change. A shop with a single employee can't work this way (the owner).
- Each unit has one barcode, and the MRP belongs to the batch: the same batch number with another MRP is refused (the owner).
