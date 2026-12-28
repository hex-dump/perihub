<script lang="ts">
  // Copy test report / Send test report for Corsair devices, G300, receivers, peripherals and unopened mice.
  import type { DeviceTestFields } from "../lib/testReport";
  import { readOnly } from "../lib/readOnly.svelte";
  import ReportSend from "./ReportSend.svelte";
  import { buildDeviceReportDraft } from "./testReportDraft";

  interface Props {
    /** What PeriHub knows about the device, for this version and system. */
    fields: (version: string, system: string) => DeviceTestFields;
    /** In the notice at the top of a page: "Send test report" as the main button, the copy beside it. */
    compact?: boolean;
  }

  let { fields, compact = false }: Props = $props();
</script>

<ReportSend
  {compact}
  tiny={!compact}
  build={(version, system, writes, names) => buildDeviceReportDraft(fields(version, system), version, system, writes, readOnly.on, names)}
/>
