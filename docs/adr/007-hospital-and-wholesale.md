# ADR-007: Hospital and wholesale
Status: accepted 2026-12-28, under the owner's instruction to continue without asking. Points under "To confirm" stay open.

## Hospital
**A service, not a user.** An HMIS connects to one branch with a key and a secret. Each request is signed: `x-signature` is the hexadecimal HMAC-SHA256 of `timestamp.method.path-and-query.body`, with `x-integration-key` and `x-timestamp` (Unix seconds, at most 5 minutes off). The secret is stored encrypted and shown once. A connection reaches its own branch only.

**Messages in.** `POST /api/v1/integrations/hmis/events` takes `encounter.opened`, `encounter.updated`, `encounter.discharged`, `order.placed` and `order.cancelled`. Each event ID counts once per connection: the same message again gets the first answer, and another message with that ID is refused. A message that fails leaves nothing behind, so the HMIS can send it again.

**One way to dispense.** An order becomes a prescription of status `recorded`. A pharmacist verifies it, and the normal checkout dispenses it, with the same stock, batch, register and compliance rules. Codes the pharmacist hasn't mapped to a medicine are refused. Nothing is substituted.

**One way to charge.** The hospital is a customer with its own credit limit, which starts at zero. What an inpatient gets goes on that account, never to the patient too: the checkout refuses a payment for it. An outpatient pays at the counter, or the hospital's account takes the whole sale. After the discharge nothing more can be dispensed; returns still can.

**Messages out.** A sale or return for a hospital patient writes `charge.posted` or `charge.reversed` to an outbox in the same transaction, numbered without gaps. The HMIS reads it with `GET /api/v1/integrations/hmis/feed?after=N` and keeps N. This server never calls out, so it has no addresses to protect and no failed deliveries to repeat.

**Ward stock.** A ward asks, someone else in the pharmacy issues, first expiry first, and unused goods come back to quarantine. The books show the cost as ward consumption; it isn't a sale. Medicines that need a prescription are refused: they need a patient's order.

## Wholesale
A customer is `retail` or `wholesale`. A wholesale customer buys whole packs at the wholesale price for the quantity, with GST included like every price here, and never above the MRP. Without a wholesale price, or without a drug licence of the buyer that is valid today, nothing is sold. A medicine that needs a prescription is refused unless the compliance owner's rules for its class allow wholesale. The invoice keeps the buyer's name, address, GSTIN and licence, and the date it is due.

## To confirm
- Whether ward stock is consumption or a taxed supply (an accountant).
- Which records wholesale of scheduled medicines needs (the compliance owner). It is refused until they allow it.
- Which patient data the HMIS sends. This contract takes the name, the hospital's number and the ward, and no diagnosis.
- **COCO HMIS itself.** This contract is ours, tested with synthetic messages. Nobody has compared it with the real system.
