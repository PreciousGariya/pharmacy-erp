# UI/UX
Modern enterprise SaaS; clean white/neutral surfaces, teal/green accents and semantic status colors. Consistent design tokens, readable font, density control, accessible contrast, visible focus, no decorative clutter. Vue 3 + TypeScript + Tailwind + shadcn-vue (validate versions).

## Workspace
Collapsible sidebar: Dashboard, Medicines, Inventory, Purchase, POS/Sales, Customers, Suppliers, Prescriptions, Payments/Accounts, Reports, Administration. Top header global branch switcher, search/command palette, tasks/alerts, user account. Permission-aware nav, breadcrumbs, recent tabs, page actions, filters, saved views; use responsive tables and drawers; avoid duplicated headings.
## Screen requirements
- Dashboard: sales/profit/net stock value, invoice count, low stock/expiry alerts, payment summary, trends, branch/time selection; no fabricated KPIs.
- Medicine catalog: search salt/brand/barcode, filters, status, price authorization, create/edit drawer, packaging/composition subforms, validated import preview.
- Inventory: batch, expiry, location, available/reserved/quarantine, cost if authorized, stock history, counts and adjustments.
- Purchase: PO/GRN/invoice matching, batch entry row editor, free quantity, tax, validation, credit and approval.
- POS: large search/scanner field, keyboard navigation and exact unit selection, batch eligibility, visible expiry, stock warnings, customer and prescription review, total/tax/discount panel, payment split/cash change, hold/resume, print receipt. Prevent double submit; keep inputs on recoverable error; never mark external pending paid.
- Expiry/recall: configurable horizon, value/quantity, supplier-return workflow, quarantine action and approval.
- Accounts: invoices, outstanding age, allocations, refunds, journal view, cash close variance.
- Reports: date/branch filters, definitions, export progress; hide restricted costs.
- Settings: tenant/branch/licence, counter/print template, roles, tax configuration, integrations and audit.
## Interaction
Keyboard shortcuts discoverable: Ctrl+K global search, configurable POS scan/search/pay/hold. Do not hijack input or browser keys. Accessible labels and error summary, loading skeleton, empty/error states; reduced-motion preference. Confirm destructive/reversal actions. Thermal/A4 print templates with print CSS and test actual output; no compulsory animation on POS.

## Implemented
- Menu in groups by kind of work (`frontend/src/lib/nav.ts`), each of which folds and stays folded on that device. Add a page there and it is in the menu and in "Jump to…".
- "Jump to…" (Ctrl+K): any page the person may open, or a search of medicines, sales or customers. `?search=` in the address starts those searches.
- Home: shortcuts and alerts for the person's own permissions, sales of 14 days from the report "Sales by day" for who may read it, and a setup guide for administrators. The guide looks at real data and disappears when done or hidden.
- `StatusBadge` gives a status one colour on every page: green is done, amber waits for someone, red needs care, grey is over. The word is always there too.
- `ListState` has the loading and empty states, `ModalForm` confirms in the corner when a form has done its work, `.panel` is the one card style. Colours are tokens in the style sheet.
- A page with something to print on its own paper puts it in a `.paper-frame` at its top level: nothing else on the page prints then (`SalePaper.vue`).

Not built: breadcrumbs, recent tabs, saved views, density control, dark mode.
