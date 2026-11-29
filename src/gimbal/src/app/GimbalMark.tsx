/** Gimbal's three nested rings, drawn in the theme's colours. Decorative. */
function GimbalMark({ size = 96 }: { size?: number }) {
  return (
    <svg className="mark" viewBox="0 0 120 120" width={size} height={size} aria-hidden="true" fill="none">
      <circle cx="60" cy="60" r="50" stroke="var(--ink)" strokeWidth="6" />
      <ellipse cx="60" cy="60" rx="21" ry="39" stroke="var(--ink-2)" strokeWidth="5" />
      <ellipse cx="60" cy="60" rx="29" ry="12" stroke="var(--signal)" strokeWidth="5" />
      <circle cx="60" cy="60" r="6" fill="var(--signal)" />
    </svg>
  );
}

export default GimbalMark;
