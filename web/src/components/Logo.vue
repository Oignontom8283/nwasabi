<script setup lang="ts">
// The logo from `assets/logo/` (version without background).
import url from "../../../assets/logo/logo.svg?url";

defineProps<{ size?: number }>();
</script>

<template>
  <img :src="url" :width="size ?? 28" :height="size ?? 28" alt="" aria-hidden="true" />
</template>

<style scoped>
img { display: block; flex: none; }
</style>
