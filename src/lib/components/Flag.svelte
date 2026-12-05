<script lang="ts">
  import { isCountryCode } from "../countries";

  let {
    code,
    title = "",
  }: {
    code: string;
    title?: string;
  } = $props();

  const safeCode = $derived(
    code && isCountryCode(code) ? code.toLowerCase() : "un",
  );
</script>

<span
  class="flag fi fi-{safeCode}"
  title={title}
  aria-hidden="true"
></span>
