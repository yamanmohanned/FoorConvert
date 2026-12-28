// Small shared controls built on Radix primitives.

import { X } from "lucide-react";
import { Dialog, Tooltip } from "radix-ui";
import { useEffect, useState, type ButtonHTMLAttributes, type ReactNode } from "react";

export function Tip({ label, keys, side, children }: { label: string; keys?: string; side?: "right" | "bottom"; children: ReactNode }) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger asChild>{children}</Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content className="tooltip" side={side ?? "bottom"} sideOffset={8}>
          {label}
          {keys && <kbd>{keys}</kbd>}
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

export function IconButton({
  label,
  keys,
  side,
  pressed,
  children,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { label: string; keys?: string; side?: "right" | "bottom"; pressed?: boolean }) {
  return (
    <Tip label={label} keys={keys} side={side}>
      <button type="button" className="icon-button" aria-label={label} aria-pressed={pressed} {...props}>
        {children}
      </button>
    </Tip>
  );
}

export function Modal({
  title,
  description,
  onClose,
  wide,
  children,
}: {
  title: string;
  description?: string;
  onClose(): void;
  wide?: boolean;
  children: ReactNode;
}) {
  return (
    <Dialog.Root open onOpenChange={(open) => !open && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim" />
        <Dialog.Content className="modal" data-wide={wide} {...(description ? {} : { "aria-describedby": undefined })}>
          <header>
            <Dialog.Title>{title}</Dialog.Title>
            <Dialog.Close className="icon-button" aria-label="Close">
              <X size={16} />
            </Dialog.Close>
          </header>
          {description && <Dialog.Description>{description}</Dialog.Description>}
          {children}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export function Check({ label, checked, onChange, hint }: { label: string; checked: boolean; onChange(v: boolean): void; hint?: string }) {
  return (
    <label className="check">
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span>
        {label}
        {hint && <small>{hint}</small>}
      </span>
    </label>
  );
}

/** A numeric field that commits on Enter or blur and reverts on Escape. */
export function NumberField({
  label,
  value,
  suffix,
  onCommit,
  disabled,
}: {
  label: string;
  value: string;
  suffix?: string;
  onCommit(value: number): void;
  disabled?: boolean;
}) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const commit = () => {
    const n = Number(text.replace(",", "."));
    if (text !== value && text.trim() !== "" && Number.isFinite(n)) onCommit(n);
    else setText(value);
  };
  return (
    <label className="field">
      <span>{label}</span>
      <span className="input-unit">
        <input
          className="num"
          inputMode="decimal"
          value={text}
          disabled={disabled}
          onChange={(e) => setText(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
            if (e.key === "Escape") setText(value);
          }}
        />
        {suffix && <em>{suffix}</em>}
      </span>
    </label>
  );
}
