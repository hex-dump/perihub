<script lang="ts" module>
  export type IconName = "keyboard" | "mouse" | "profiles" | "settings" | "report" | "heart" | "chat" | "discord" | "issue" | "star" | "coffee" | "plus" | "restore" | "off" | "copy" | "paste" | "swap" | "share" | "undo" | "right" | "close" | "back" | "down" | "gear" | "edit" | "dpi" | "light" | "palette" | "power" | "lock" | "unlock" | "pulse" | "info" | "search" | "memory";
</script>

<script lang="ts">
  // Line icons, drawn on a 24×24 grid.
  interface Props {
    size?: number;
    name: IconName;
  }

  let { name, size = 20 }: Props = $props();
</script>

<svg viewBox="0 0 24 24" width={size} height={size} fill="none" stroke="currentColor" stroke-width="1.8"
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#if name === "keyboard"}
    <rect x="2.5" y="6" width="19" height="12" rx="2.5" />
    <path d="M6.5 10h.01M10 10h.01M13.5 10h.01M17 10h.01M8 14h8" />
  {:else if name === "mouse"}
    <rect x="6.5" y="3" width="11" height="18" rx="5.5" />
    <path d="M12 7v3" />
  {:else if name === "profiles"}
    <path d="M12 3.5 3.5 8 12 12.5 20.5 8z" />
    <path d="m3.5 12.5 8.5 4.5 8.5-4.5" />
    <path d="m3.5 16.5 8.5 4.5 8.5-4.5" />
  {:else if name === "heart"}
    <path d="M12 20.5s-8-4.7-8-10.6A4.4 4.4 0 0 1 12 7.4a4.4 4.4 0 0 1 8 2.5c0 5.9-8 10.6-8 10.6z" />
  {:else if name === "chat"}
    <path d="M4.5 5h15a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5H10l-4.5 3.5V17h-1A1.5 1.5 0 0 1 3 15.5v-9A1.5 1.5 0 0 1 4.5 5z" />
  {:else if name === "discord"}
    <path d="M8 6.2c1.3-.5 2.6-.7 4-.7s2.7.2 4 .7c1.6 2.3 2.6 5 2.9 8.3-1.2.9-2.5 1.5-3.8 1.9l-.8-1.4M8 6.2C6.4 8.5 5.4 11.2 5.1 14.5c1.2.9 2.5 1.5 3.8 1.9l.8-1.4M8.8 15.2c2.1.6 4.3.6 6.4 0" />
    <circle cx="9.4" cy="11.4" r=".9" />
    <circle cx="14.6" cy="11.4" r=".9" />
  {:else if name === "issue"}
    <circle cx="12" cy="12" r="8.5" />
    <circle cx="12" cy="12" r="1.8" />
  {:else if name === "star"}
    <path d="m12 3.5 2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.9 6.8 19.7l1-5.9-4.3-4.1 5.9-.8z" />
  {:else if name === "coffee"}
    <path d="M4.5 9h12v5.5a4.5 4.5 0 0 1-4.5 4.5h-3a4.5 4.5 0 0 1-4.5-4.5z" />
    <path d="M16.5 10.5h1.5a2.5 2.5 0 0 1 0 5h-1.8M8 3.5v2.5M12 3.5v2.5" />
  {:else if name === "search"}
    <circle cx="10.5" cy="10.5" r="6.500" />
    <path d="m15.500 15.500 5 5" />
  {:else if name === "memory"}
    <rect x="6.5" y="6.5" width="11" height="11" rx="2" />
    <path d="M9.5 3v3.500M14.500 3v3.500M9.500 17.500V21M14.500 17.500V21M3 9.500h3.500M3 14.500h3.500M17.500 9.500H21M17.500 14.500H21" />
  {:else if name === "plus"}
    <path d="M12 5v14M5 12h14" />
  {:else if name === "restore"}
    <path d="M4 9h10a6 6 0 0 1 0 12H9M4 9l4-4M4 9l4 4" />
  {:else if name === "off"}
    <circle cx="12" cy="12" r="8.5" /><path d="m6 6 12 12" />
  {:else if name === "copy"}
    <rect x="9" y="9" width="11" height="11" rx="2" /><path d="M15 5V4H4v11h1" />
  {:else if name === "paste"}
    <rect x="5" y="5" width="14" height="16" rx="2" /><path d="M9 3h6v4H9z" />
  {:else if name === "swap"}
    <path d="M4 8h15l-4-4M20 16H5l4 4" />
  {:else if name === "share"}
    <rect x="3" y="4" width="8" height="8" rx="2" /><rect x="13" y="12" width="8" height="8" rx="2" /><path d="M14 8h3v1M7 15v1h3" />
  {:else if name === "undo"}
    <path d="M4 12a8 8 0 1 0 3-6M4 4v5h5" />
  {:else if name === "right"}
    <path d="m9 6 6 6-6 6" />
  {:else if name === "close"}
    <path d="M6 6l12 12M18 6 6 18" />
  {:else if name === "back"}
    <path d="M19 12H5M11 6l-6 6 6 6" />
  {:else if name === "gear"}
    <circle cx="12" cy="12" r="3" />
    <path d="M10.300 3.500h3.400l.6 2.500 1.800 1 2.400-.7 1.700 2.900-1.800 1.800v2l1.800 1.800-1.700 2.900-2.400-.7-1.800 1-.6 2.500h-3.400l-.6-2.500-1.800-1-2.400.7-1.700-2.900L5.600 13v-2L3.800 9.200l1.700-2.900 2.400.7 1.800-1z" />
  {:else if name === "palette"}
    <path d="M12 3.500a8.500 8.500 0 1 0 0 17c1.500 0 2-1 1.600-2.200-.5-1.500.3-2.800 1.900-2.800h2A3 3 0 0 0 20.500 12.500c0-5-3.800-9-8.500-9z" />
    <path d="M8 11h.01M11 7.500h.01M15.500 9h.01" />
  {:else if name === "power"}
    <path d="M12 3.500v8M7 6.800a7.500 7.500 0 1 0 10 0" />
  {:else if name === "lock"}
    <rect x="5" y="10.500" width="14" height="10" rx="2.500" />
    <path d="M8 10.500V8a4 4 0 0 1 8 0v2.500" />
  {:else if name === "unlock"}
    <rect x="5" y="10.500" width="14" height="10" rx="2.500" />
    <path d="M8 10.500V7a4 4 0 0 1 7.700-1.500" />
  {:else if name === "pulse"}
    <path d="M3 12h4l2.500-7 5 14 2.500-7h4" />
  {:else if name === "info"}
    <circle cx="12" cy="12" r="8.500" />
    <path d="M12 11v5M12 8h.01" />
  {:else if name === "down"}
    <path d="m6 9 6 6 6-6" />
  {:else if name === "edit"}
    <path d="M4 20l1-4.5L16.5 4 20 7.5 8.5 19z" />
    <path d="m14 6.5 3.5 3.5" />
  {:else if name === "dpi"}
    <circle cx="12" cy="12" r="6.5" />
    <path d="M12 2.5v5M12 16.500v5M2.500 12h5M16.500 12h5" />
  {:else if name === "light"}
    <path d="M9 17.500a6.500 6.500 0 1 1 6 0V19H9zM10 21.500h4" />
  {:else if name === "report"}
    <path d="M21 3 3 10.5l7 3 3 7.5z" />
    <path d="M10 13.5 21 3" />
  {:else}
    <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
    <circle cx="15" cy="7" r="2" />
    <circle cx="9" cy="17" r="2" />
  {/if}
</svg>
