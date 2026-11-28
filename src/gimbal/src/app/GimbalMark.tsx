/** Gimbal's three nested rings, drawn in the theme's colours. Decorative. */
function GimbalMark() {
  return (
    <svg className="mark" viewBox="0 0 120 120" width="96" height="96" aria-hidden="true" fill="none">
      <circle cx="60" cy="60" r="50" stroke="var(--text)" strokeWidth="6" />
      <ellipse cx="60" cy="60" rx="21" ry="39" stroke="var(--accent)" strokeWidth="5" />
      <ellipse cx="60" cy="60" rx="29" ry="12" stroke="var(--highlight)" strokeWidth="5" />
      <circle cx="60" cy="60" r="6" fill="var(--highlight)" />
    </svg>
  );
}

export default GimbalMark;
