export default function AppIcon(props: {
  uid: string;
  size?: number;
  class?: string;
}) {
  const size = () => props.size ?? 28;
  const bgId = () => `rr-bg-${props.uid}`;
  const blueId = () => `rr-blue-${props.uid}`;
  const greyId = () => `rr-grey-${props.uid}`;
  const hubId = () => `rr-hub-${props.uid}`;
  const maskId = () => `rr-mask-${props.uid}`;

  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 512 512"
      width={size()}
      height={size()}
      class={props.class}
      role="img"
      aria-label="RuneRing"
    >
      <defs>
        <linearGradient id={bgId()} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#FFFFFF" />
          <stop offset="100%" stop-color="#F1F4F8" />
        </linearGradient>
        <linearGradient id={blueId()} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="#38A1FF" />
          <stop offset="52%" stop-color="#0A84FF" />
          <stop offset="100%" stop-color="#0066E8" />
        </linearGradient>
        <linearGradient id={greyId()} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="#E3E7EE" />
          <stop offset="100%" stop-color="#CFD5DF" />
        </linearGradient>
        <linearGradient id={hubId()} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="#FFFFFF" />
          <stop offset="100%" stop-color="#F5F7FA" />
        </linearGradient>
        <mask id={maskId()}>
          <rect width="512" height="512" fill="black" />
          <circle cx="256" cy="256" r="166" fill="white" />
          <circle cx="256" cy="256" r="68" fill="black" />
          <line x1="256" y1="76" x2="256" y2="436" stroke="black" stroke-width="14" />
          <line x1="76" y1="256" x2="436" y2="256" stroke="black" stroke-width="14" />
        </mask>
      </defs>
      <rect
        x="20"
        y="20"
        width="472"
        height="472"
        rx="112"
        ry="112"
        fill={`url(#${bgId()})`}
        stroke="#D5DBE5"
        stroke-width="4"
      />
      <rect
        x="23"
        y="23"
        width="466"
        height="466"
        rx="109"
        ry="109"
        fill="none"
        stroke="#FFFFFF"
        stroke-opacity="0.9"
        stroke-width="2"
      />
      <g mask={`url(#${maskId()})`}>
        <path d="M 256 256 L 256 76 A 180 180 0 0 1 436 256 Z" fill={`url(#${greyId()})`} />
        <path d="M 256 256 L 436 256 A 180 180 0 0 1 256 436 Z" fill={`url(#${greyId()})`} />
        <path d="M 256 256 L 256 436 A 180 180 0 0 1 76 256 Z" fill={`url(#${greyId()})`} />
        <path d="M 256 256 L 76 256 A 180 180 0 0 1 256 76 Z" fill={`url(#${blueId()})`} />
      </g>
      <circle
        cx="256"
        cy="256"
        r="62"
        fill={`url(#${hubId()})`}
        stroke="#D8DEE8"
        stroke-width="3"
      />
    </svg>
  );
}
