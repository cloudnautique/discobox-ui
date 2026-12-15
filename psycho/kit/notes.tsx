import { CALLOUT, CALLOUT_SECONDARY, CAPTION, Caption } from "./text";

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
