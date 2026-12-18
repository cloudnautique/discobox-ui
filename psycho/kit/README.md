# PsychoScript component kit

Import reusable visual components from the corresponding file in `psycho/kit`.
Views never define their own reusable visual components. A one-off layout
helper or a view that binds domain data and actions to kit components can
stay in the view. Put styled reusable pieces and their named variants here.

| File | Components |
| --- | --- |
| `text.tsx` | `Label`, `Caption`, `Heading`, `Muted`, and shared text styles |
| `buttons.tsx` | `Button` (compact, prominent, menu, icon, rail, primary, secondary, ghost; every text variant is labelled by `title`), `Link` |
| `cards.tsx` | `Card`, `Section`, `SelectionBar` |
| `notes.tsx` | `Note`, `Warning`, `StateNote` |
| `indicators.tsx` | `Pill`, `Dot`, `Light`, `ActivityMarker`, `Badge`, `StatusBadge` |
| `rows.tsx` | `NavRow`, `SelectableRow`, `SectionHeader`, `GroupRow`, `Fact`, `ProgressRow`, `Header`, `Hairline`, `FirstRunStep`, `SetupStep`, `CheckRow`, `UsageMeter`, `ItemRow`, `TaskRow` |
| `tabs.tsx` | `TabBar` |
| `empty.tsx` | `Empty` |
| `feed.tsx` | `OutcomeRow` |
| `lines.tsx` | `QuietLine`, `ChevronRow` |
| `usage.tsx` | `UsageAgentRow`, `UsageRestLine` |
| `avatar.tsx` | `Avatar` (with `agent`, an agent's glyph tile), `initialsOf` |
| `chat.tsx` | `Bubble`, `TimeLine`, `FoldLine`, `TimedRow`, `Said` |
| `form.tsx` | `Form`, `Line`, `Switch`, `Disclosure`, `Toggle`, `Radio`, `Code` |
