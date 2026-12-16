import { CALLOUT, CALLOUT_SECONDARY, CALLOUT_SEMIBOLD, CAPTION, Caption } from "./text";

/** Wrapped supporting copy at callout, caption, or form-row density. */
export function Note({ children, variant = "callout", fullWidth }: {
  children: string;
  variant?: "callout" | "caption" | "form" | "paragraph";
  fullWidth?: boolean;
}) {
  if (variant === "form") return <col px={12} py={9}><Caption fullWidth text={children} /></col>;
  if (variant === "caption") return <text {...CAPTION} wrap>{children}</text>;
  if (variant === "paragraph") return <text size={13} color="text-secondary" wrap>{children}</text>;
  return <text {...CALLOUT_SECONDARY} wrap {...(fullWidth === true ? { w: "full" as const } : {})}>{children}</text>;
}

/** Wrapped warning text with optional selection for diagnostics. */
export function Warning({ children, selectable }: { children: string; selectable?: boolean }) {
  return <text {...CALLOUT} color="warning" wrap {...(selectable === true ? { selectable: true } : {})}>{children}</text>;
}

/** What a box is doing or why it isn't running, in a row: a spinner, a pause or an alert, then a
 * title and the line that explains it. */
export function StateNote({ k, title, detail, state }: {
  k: string;
  title: string;
  detail: string;
  state: "working" | "stopped" | "failed";
}) {
  return (
    <row key={k} w="full" px={16} pb={10} gap={10} align="start" role="group" label={title}>
      <box h={18} center>
        {state === "working"
          ? <spinner size={14} />
          : state === "failed"
            ? <icon size={14} color="danger">{"alert" as const}</icon>
            : <icon size={14} color="text-secondary">{"pause-circle" as const}</icon>}
      </box>
      <col grow={1} minW={0} gap={2}>
        <text {...CALLOUT_SEMIBOLD} color={state === "failed" ? "danger" : "text"}>{title}</text>
        <text {...CAPTION} wrap selectable={state === "failed"}>{detail}</text>
      </col>
    </row>
  );
}
