import { useId } from "react";
import "./hyperMark.css";

/** A four-point spark caught mid-spin: each arm sweeps into the next, and the accent warms into the signal colour across it. */
const SPARK =
  "M12 .8C12.77 9.31 15.13 8.64 23.2 12C14.69 12.77 15.36 15.13 12 23.2C11.23 14.69 8.87 15.36 .8 12C9.31 11.23 8.64 8.87 12 .8Z";

/** Gimbal's Hyper key mark. Decorative; its control supplies the label. */
export default function HyperMark({ size = 20 }: { size?: number }) {
  // Each instance needs its own gradient ids: a shared id resolves to the first copy, which breaks if that copy is hidden.
  const id = `hm${useId().replace(/[^\w-]/g, "")}`;
  return (
    <svg className="hyper-mark" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" focusable="false">
      <defs>
        <linearGradient id={`${id}-fill`} gradientUnits="userSpaceOnUse" x1="5" y1="3" x2="19" y2="21">
          <stop offset="0" className="hm-cool" />
          <stop offset=".4" className="hm-orchid" />
          <stop offset=".68" className="hm-rose" />
          <stop offset="1" className="hm-warm" />
        </linearGradient>
        <radialGradient id={`${id}-core`} gradientUnits="userSpaceOnUse" cx="12" cy="12" r="4.5">
          <stop offset="0" className="hm-core" stopOpacity=".6" />
          <stop offset=".4" className="hm-core" stopOpacity=".27" />
          <stop offset="1" className="hm-core" stopOpacity="0" />
        </radialGradient>
      </defs>
      <path d={SPARK} fill={`url(#${id}-fill)`} />
      <path d={SPARK} fill={`url(#${id}-core)`} />
    </svg>
  );
}
