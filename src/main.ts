import { createApp } from 'vue'
import 'katex/dist/katex.min.css'
import App from './App.vue'
import { initThemeWatcher } from './stores/app'
import './styles/tokens.css'
import './styles/base.css'
import './styles/markdown.css'

initThemeWatcher()
createApp(App).mount('#app')
import './styles/studio.css'
