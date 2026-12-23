<script lang="ts">
  let { checked, onchange, label }: { checked: boolean; onchange: (on: boolean) => void; label: string } = $props();
</script>

<input type="checkbox" role="switch" class="switch" aria-label={label} {checked} onchange={(e) => onchange(e.currentTarget.checked)} />
