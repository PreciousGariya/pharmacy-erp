# ADR-005: Compliance gate, registers and recalls
Status: accepted as a reversible default, 2026-12-28 (engineering decision). It holds no legal rule: every rule is entered and signed by the pharmacy's own compliance owner.

## Decision
**A branch is on trial until people sign it off.** docs/COMPLIANCE.md lists seven areas to check. Someone with `compliance.approve` signs each one for a branch with the official reference, jurisdiction, interpretation, their credential and a review date. With all seven signed and a current licence, new receipts say "Tax invoice". Until then they say "Trial receipt, not a tax invoice". The software can't judge a signer's qualification: the owner decides who gets the "Compliance owner" role.

**It fails closed.**
- A signed-off branch without a current licence can't sell at all.
- A signed-off branch can't sell a scheduled class before someone enters the rules for that class.
- A sign-off past its review date stays valid but raises an alert.

**Rules for a class** (Schedule H, H1, X) belong to a branch, because they may differ by state: whether it is sold, whether the prescription needs the prescriber's registration, the patient's address or a scan, and for how many days it is valid. A new version replaces the old one from its date. Old versions stay.

**The register is a view of what was sold**, not a second record that could differ: scheduled sale lines with their prescription, patient, prescriber, batch and pharmacist. Opening it leaves an audit event without patient data.

**Scans** are stored encrypted with `APP_KEY` on the private disk, in a folder of the tenant. Only `prescriptions.view` in the branch opens one, and each view is audited. Losing `APP_KEY` loses them.

**Recalling a batch opens a recall** that shows where the batch came from, where it is and who bought it. It closes when no stock is left, or is withdrawn, which leaves the batch blocked until someone releases it.

**Destroying stock** is a stock adjustment of its own kind with the method, witness and certificate, asked for by one person and approved by another. Saleable stock can only be destroyed when it has expired or was recalled.

**Nothing is deleted.** The software has no retention period: it keeps records until the owner decides how long.

## To confirm by the compliance owner
- The seven areas, and which columns each register needs by law.
- How long to keep prescriptions, scans and registers, and what privacy law says about deleting them.
- Whether destroying stock needs a GST credit to be paid back (an accountant).
