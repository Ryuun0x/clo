<script lang="ts">
  import { pictureOf, want } from "./pictures.svelte";

  let { icons, size = 32 }: { icons: string[]; size?: number } = $props();

  const picture = $derived(pictureOf(icons));
  $effect(() => want(icons));
</script>

<span class="icon" style:width="{size}px" style:height="{size}px">
  {#if picture?.crop}
    <span class="crop" style="background-image: url('{picture.url}'); {picture.crop}"></span>
  {:else if picture}
    <img src={picture.url} alt="" loading="lazy" decoding="async" />
  {/if}
</span>

<style>
  .icon {
    position: relative;
    display: inline-block;
    flex: none;
  }

  .crop,
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  img {
    object-fit: contain;
  }
</style>
