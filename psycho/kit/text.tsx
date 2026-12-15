import type { Child, IconName, TextProps } from "@rune/ui";

export const CAPTION: TextProps = { size: 10.5, color: "text-secondary" };
export const CAPTION_SEMIBOLD: TextProps = { size: 10.5, weight: "semibold", color: "text" };
export const MONO_CAPTION: TextProps = { size: 10.5, mono: true, color: "text" };
export const CALLOUT: TextProps = { size: 12, color: "text" };
export const CALLOUT_SECONDARY: TextProps = { size: 12, color: "text-secondary" };
export const CALLOUT_MEDIUM: TextProps = { size: 12, weight: "medium", color: "text" };
export const CALLOUT_SEMIBOLD: TextProps = { size: 12, weight: "semibold", color: "text" };
export const HEADLINE: TextProps = { size: 13, weight: "semibold", color: "text" };

export const T = {
  caption: { size: 11.5, color: "text-secondary" } as TextProps,
  label: { size: 12, weight: 600, color: "text-tertiary" } as TextProps,
};

type LabelProps = { children: string; variant?: "section" | "strong" | "wrapped" | "field" | "group" | "caption" };

/** A compact label for a section, group, or field. */
export function Label({ children, variant = "section" }: LabelProps) {
  if (variant === "strong") return <text {...CALLOUT_SEMIBOLD}>{children}</text>;
  if (variant === "wrapped") return <text {...CALLOUT_SEMIBOLD} wrap>{children}</text>;
  if (variant === "field") return <text {...CALLOUT_MEDIUM}>{children}</text>;
  if (variant === "group") return <text {...CAPTION} weight="semibold" color="text-tertiary" px={4} pt={8} pb={3}>{children}</text>;
  if (variant === "caption") return <text {...CAPTION} weight="semibold">{children}</text>;
  return <text {...T.label} role="heading" label={children} noWrap>{children}</text>;
}

/** Secondary caption text that wraps, optionally filling the available width. */
export function Caption({ text, fullWidth }: { text: string; fullWidth?: boolean }) {
  return <text {...CAPTION} wrap {...(fullWidth === true ? { w: "full" as const } : {})}>{text}</text>;
}

/** A small heading with optional supporting text, glyph, or trailing control. */
export function Heading(p:
  | { variant: "plain"; text: string }
  | { variant: "with-icon"; text: string; glyph: IconName }
  | { variant: "with-help"; text: string; help?: string }
  | { variant: "with-action"; children: string; right?: Child; tall?: boolean }
) {
  if (p.variant === "plain") return <text {...HEADLINE}>{p.text}</text>;
  if (p.variant === "with-icon") {
    return (
      <row gap={7} align="center">
        <icon size={14} color="text-secondary">{p.glyph}</icon>
        <text {...CALLOUT_MEDIUM}>{p.text}</text>
      </row>
    );
  }
  if (p.variant === "with-help") {
    return (
      <col w="full" gap={3} pt={6}>
        <Label>{p.text}</Label>
        {p.help !== undefined && <text {...T.caption} wrap>{p.help}</text>}
      </col>
    );
  }
  return (
    <row w="full" gap={10} align="center" {...(p.tall === true ? { h: 30 } : {})}>
      <text size={14} weight={600} color="text" role="heading" label={p.children} grow={1}>{p.children}</text>
      {p.right}
    </row>
  );
}

/** Wrapped tertiary text at the shell caption size. */
export function Muted({ children }: { children: string }) {
  return <text {...T.caption} color="text-tertiary" wrap w="full">{children}</text>;
}
