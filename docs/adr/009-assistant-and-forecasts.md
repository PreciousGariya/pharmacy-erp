# ADR-009: Reading documents, finding reports, and reorder forecasts
Status: accepted 2026-12-28, under the owner's instruction to continue without asking. Points under "To confirm" stay open.

## The assistant proposes, a person decides
A language model does three small jobs: it copies a supplier's invoice into the fields of a goods receipt, it copies a prescription into the fields of a prescription record, and it finds the report that answers a question. It has no tools. Nothing it returns is saved: the answer fills in a form, and the person's own request saves it through the normal endpoint, with that endpoint's permissions and checks. A receipt still has to be posted and a prescription still has to be verified by a pharmacist. It never dispenses, orders, approves or advises.

**Matching is ours, not the model's.** The model copies text. Our code compares it with the tenant's own medicines. For an invoice, a name that is the same but for spaces, case and punctuation is filled in; anything else is a suggestion to click. For a prescription every medicine is a click, always, next to what the paper says.

**What it read is checked.** Dates, amounts and expiry dates that don't parse are left empty. The lines of an invoice are added up and compared with its printed total.

**A question gets a report, not an answer.** The model sees the question, today's date, and the titles of the reports this person may open. It picks one with dates. The person's browser then opens that report as usual. So it never sees a figure, can't make one up, and can't show what the person may not see. A choice outside the list is refused.

**Text in a document is not an instruction.** A malicious document can at worst fill in wrong text that a person then checks.

## Off until two people turn it on
1. The operator of the server names a provider in `AI_PROVIDER`. A key alone turns nothing on.
2. The tenant's administrator switches on each job by itself. The page says what leaves the building. Prescriptions hold patient data, so they have their own switch.

Each sending is written to the audit trail before it happens: who, which job, which provider, and the file's hash. The content, the question and the answer are not recorded, and errors are logged by kind only, because the framework's error holds the model's text. The file isn't kept unless the person saves the prescription, which stores it as its scan.

The framework's AI module talks to the provider (Anthropic, OpenAI, Gemini, or Ollama on our own server). With Anthropic, `ANTHROPIC_MODEL=claude-opus-5-6` is suggested. Anthropic keeps what is sent to that model for 30 days. Ollama sends nothing outside, but its accuracy must be measured like any other's.

## Accuracy
`ai:evaluate` sends the synthetic documents and questions in `tests/fixtures/assistant` to the configured provider and prints how many fields came back right. It costs money, so nothing runs it by itself. **It has never been run against a real model, because no provider is authorized.** Don't switch the assistant on for real work before it has.

## Reorder forecast
A report, not a model: the average daily use over up to 90 days, times 37 days (30 days of stock and 7 to deliver), less what is in stock and on order, and never less than the reorder level asks for. Use is what was sold and issued to wards, less what came back. Each line also shows what the same method would have said 30 days ago next to what was really used, so everyone can see how far to trust it. It orders nothing.

On made-up use, 30 days were off by 10% on average when use is steady, and by 28% when it doubles in 100 days: it is late for rising use. The reorder level guards against that.

It doesn't know seasons, trends or days without stock.

## To confirm
- Which provider, if any, and under which contract. Whether patient data may go to it at all, and what patients must be told (the owner, with legal advice).
- The 30 and 7 days, which are guesses. A supplier's real delivery time may differ.
