import "./hyperMark.css";

/** Four modifier keys meeting as one prismatic spark. Decorative; its control supplies the label. */
export default function HyperMark({ size = 20 }: { size?: number }) {
  return (
    <svg className="hyper-mark" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" focusable="false">
      <path d="M12 1 15.5 8.5 12 12 8.5 8.5Z" fill="var(--accent)" />
      <path d="M23 12 15.5 15.5 12 12 15.5 8.5Z" fill="var(--ty-url)" />
      <path d="M12 23 8.5 15.5 12 12 15.5 15.5Z" fill="var(--ty-rearrange)" />
      <path d="M1 12 8.5 8.5 12 12 8.5 15.5Z" fill="var(--ty-app)" />
      <path d="M12 1V12L8.5 8.5ZM23 12H12L15.5 15.5ZM12 23V12L15.5 15.5ZM1 12H12L8.5 8.5Z" fill="var(--surface)" fillOpacity=".24" />
      <path d="m12 10.5 1.5 1.5-1.5 1.5-1.5-1.5Z" fill="var(--surface)" />
    </svg>
  );
}
