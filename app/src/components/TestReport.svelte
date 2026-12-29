<script lang="ts">
  import type { MouseInfo } from "../lib/api";
  import { readOnly } from "../lib/readOnly.svelte";
  import ReportSend from "./ReportSend.svelte";
  import { buildMouseReportDraft } from "./testReportDraft";

  interface Props {
    mouse: MouseInfo;
    /** In the notice at the top of a page: "Send test report" as the main button, the copy beside it. */
    compact?: boolean;
  }

  let { mouse, compact = false }: Props = $props();
</script>

<ReportSend
  {compact}
  build={(version, system, writes, names) => buildMouseReportDraft(mouse, version, system, writes, readOnly.on, names)}
/>
