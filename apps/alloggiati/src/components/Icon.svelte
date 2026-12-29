<script lang="ts" module>
  const PATHS = {
    home: "M3 11.5 12 4l9 7.5M5.5 9.5V20h13V9.5M10 20v-6h4v6",
    list: "M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01",
    file: "M14 3H6v18h12V7zM14 3v4h4M9 12h6M9 16h6",
    gear: "M4 7h9M17 7h3M4 17h3M11 17h9M13 7a2 2 0 1 0 4 0 2 2 0 1 0-4 0M7 17a2 2 0 1 0 4 0 2 2 0 1 0-4 0",
    plus: "M12 5v14M5 12h14",
    minus: "M5 12h14",
    camera: "M4 8h3.5L9 5.5h6L16.5 8H20v11H4zM8.5 13a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0",
    image: "M4 5h16v14H4zM4 16l5-5 4 4 2.5-2.5L20 17M14.5 9h.01",
    edit: "M4 20h4L19 9l-4-4L4 16zM13 7l4 4",
    back: "M19 12H5M11 6l-6 6 6 6",
    next: "M9 6l6 6-6 6",
    close: "M6 6l12 12M18 6 6 18",
    ok: "M5 12.5 10 17.5 19.5 7",
    alert: "M12 4 2.5 20h19zM12 10v5M12 17.5h.01",
    info: "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0M12 11v5M12 8h.01",
    help: "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .8-1 1.7M12 16.5h.01",
    sync: "M20 11a8 8 0 0 0-14.5-3.5L4 9M4 4v5h5M4 13a8 8 0 0 0 14.5 3.5L20 15M20 20v-5h-5",
    folder: "M3 6h6l2 2.5h10V19H3z",
    person: "M8 8a4 4 0 1 0 8 0 4 4 0 1 0-8 0M4.5 20.5a7.5 7.5 0 0 1 15 0",
    family: "M5.5 8a3 3 0 1 0 6 0 3 3 0 1 0-6 0M2.5 20a6 6 0 0 1 12 0M15 11.5a2.5 2.5 0 1 0 0-5M17 14.2a5 5 0 0 1 4.5 5.8",
    group:
      "M9 9a3 3 0 1 0 6 0 3 3 0 1 0-6 0M6.5 20a5.5 5.5 0 0 1 11 0M2.5 8.5a2 2 0 1 0 4 0 2 2 0 1 0-4 0M17.5 8.5a2 2 0 1 0 4 0 2 2 0 1 0-4 0M1.5 17a4 4 0 0 1 4-3.5M22.5 17a4 4 0 0 0-4-3.5",
    trash: "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13",
  } as const;
  export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
  let { name, size = 24 }: { name: IconName; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={PATHS[name]} />
</svg>

<style>
  svg {
    flex: none;
  }
</style>
