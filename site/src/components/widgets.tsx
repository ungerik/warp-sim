// The slider, the switch and the play icon every page uses (widgets.css has their look and
// the other widgets, which are plain elements with a `ui-*` class).

import { createContext, type CSSProperties, type ReactNode, useContext, useId } from 'react';

import './widgets.css';

/** How far along a slider stands, for the filled part of its track. */
export function fillStyle(value: number, min: number, max: number): CSSProperties {
  const share = max > min && Number.isFinite(value) ? (value - min) / (max - min) : 0;
  return { '--ui-fill': `${(Math.min(Math.max(share, 0), 1) * 100).toFixed(2)}%` } as CSSProperties;
}

/**
 * True while the values a figure's controls would show are not known yet
 * (its scene file is not read): its dials show "…" then, as the prerendered
 * HTML does, instead of numbers the scene does not have.
 */
export const ValuesPending = createContext(false);

/**
 * A labelled slider: the label and the value on one line, the slider under
 * them. The value is no live region (the slider announces `text` itself); it
 * keeps the place of `widest`, so dragging moves nothing beside it.
 */
export function Dial({
  label,
  value,
  min,
  max,
  step,
  text,
  announce,
  widest,
  disabled,
  onChange,
}: {
  label: ReactNode;
  value: number;
  min: number;
  max: number;
  step: number;
  /** The value as shown. */
  text: string;
  /** The value as announced, where it says more than `text`. */
  announce?: string;
  /** The widest text the value shows. */
  widest?: string;
  disabled?: boolean;
  onChange: (value: number) => void;
}) {
  const id = useId();
  const pending = useContext(ValuesPending);
  return (
    <span className="ui-dial">
      <label htmlFor={id}>{label}</label>
      <input
        id={id}
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        aria-valuetext={pending ? '…' : (announce ?? text)}
        style={fillStyle(value, min, max)}
        onChange={(e) => onChange(Number(e.target.value))}
      />
      <span className={`ui-dial-value${widest ? ' ui-keep' : ''}`} data-keep={widest} aria-hidden="true">
        <span>{pending ? '…' : text}</span>
      </span>
    </span>
  );
}

/** An on/off switch: a checkbox and its label. */
export function Switch({
  checked,
  disabled,
  onChange,
  children,
}: {
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
  children: ReactNode;
}) {
  return (
    <label className="ui-switch">
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      {children}
    </label>
  );
}

/** A play button's icon: Pause while playing, else Play. */
export function PlayPauseIcon({ playing }: { playing: boolean }) {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d={playing ? 'M3.5 2.5h3v11h-3zM9.5 2.5h3v11h-3z' : 'M4 2.5v11l9-5.5z'} />
    </svg>
  );
}
