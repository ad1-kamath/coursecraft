<script setup lang="ts">
import { useContent } from '../content'
import { REPO } from '../site'

const t = useContent()
</script>

<template>
  <footer class="site-footer">
    <div class="wrap">
      <span>{{ t.footer.licence }}</span>
      <a :href="`${REPO}/blob/main/CHANGELOG.md`">{{ t.footer.changelog }}</a>
      <a :href="`${REPO}/issues`">{{ t.footer.issues }}</a>
    </div>
  </footer>
</template>
