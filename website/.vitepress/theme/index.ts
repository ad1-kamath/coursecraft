import type { Theme } from 'vitepress'
import { defineAsyncComponent } from 'vue'
import '@fontsource-variable/gabarito/index.css'
import '@fontsource-variable/inter/index.css'
import './style.css'
import Layout from './Layout.vue'

export default {
  Layout,
  enhanceApp({ app }) {
    // For the Markdown pages of the documentation.
    app.component('DownloadFiles', defineAsyncComponent(() => import('./DownloadFiles.vue')))
  },
} satisfies Theme
