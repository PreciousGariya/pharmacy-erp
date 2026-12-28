# ADR-008: Plans, platform administrators and online orders
Status: accepted 2026-12-28, under the owner's instruction to continue without asking. Points under "To confirm" stay open.

## SaaS
**Platform administrators** run the service, not a pharmacy. The console command `platform:admin` makes one; no page can. They must use two-factor sign-in. They create tenants, set plans, and suspend tenants. They see counts, never patients, sales or stock.

**Plans** set how many active branches and members a tenant may have, and which of `hospital`, `wholesale` and `online_orders` it may start using. A plan only ever takes away: a feature in the plan still needs the user's own permission.

**When a plan ends or shrinks** nothing is deleted and nothing stops at the counter. Nobody can add branches or members or start a feature, and the online shop closes. Only a platform administrator suspends a tenant, on purpose: that blocks every sign-in to it and keeps all data. Stopping dispensing because of an unpaid bill could hurt a patient, so the software never does it alone.

**Support access** is a membership with an end date. The tenant's own administrator adds the support person with the roles they choose; access ends by itself, and the audit trail shows it all. There is no way in without the tenant. A member with an end date doesn't count as the tenant's administrator.

**Usage** is counted when asked, from the tenant's own records. Nothing is billed.

## Online orders
**A branch has one online shop** at `/shop/{name}`, closed until an administrator opens it. Staff publish each medicine by hand. The shop shows prices and whether something is in stock, never how much.

**What may be published.** Over-the-counter medicines that need no prescription. A scheduled one only when the compliance owner's rules for its class allow online orders; then the customer must bring the original prescription. This is checked again when the shop is shown and when an order is placed.

**An order is a request, not a sale.** It takes no stock and no money, so strangers can't empty the shelves. Staff accept it: that reserves the stock, first expiry first, for the shop's holding time. The customer collects and pays at the counter through the normal checkout, with its prescription, register, expiry and recall checks. An order that nobody accepts or collects in time ends by itself, and its reservation holds nothing from that moment.

**The customer's link** holds a random key made by their browser. The server stores only its hash, and the key stays behind the `#` of the address, which browsers don't send. The same key makes sending an order twice harmless.

## To confirm
- Whether medicines may be offered to the public online at all, which ones, and what the page must show (the compliance owner). No delivery is offered.
- How long the name and phone number on an order that wasn't collected are kept. Nothing is deleted today.
- Prices and names of the plans, and billing.
- WhatsApp: not built, because nobody authorized it or named a provider.
