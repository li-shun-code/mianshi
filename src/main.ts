import { createApp } from 'vue';
import ElementPlus from 'element-plus';
import zhCn from 'element-plus/es/locale/lang/zh-cn';
import 'element-plus/dist/index.css';
import './styles/main.css';
import App from './App.vue';
import { applyThemeToDocument, getActiveTheme } from './utils/themeStore';

// 启动前立即应用已持久化主题，避免首屏闪烁
applyThemeToDocument(getActiveTheme());

const app = createApp(App);
app.use(ElementPlus, { locale: zhCn });
app.mount('#app');
