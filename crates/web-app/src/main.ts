// Entry: mount the app with the shared style sheets.
import { createApp } from 'vue';
import App from './App.vue';
import './styles/base.css';
import './styles/theme.css';

createApp(App).mount('#app');
