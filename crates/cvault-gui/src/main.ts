import { createApp } from "vue";
import { createPinia } from "pinia";
import ElementPlus from "element-plus";
import zhCn from "element-plus/es/locale/lang/zh-cn";
import "element-plus/dist/index.css";
import "./styles/cvault-view.css";
import "./styles/theme.css";          // 全局主题变量 + 深色模式
import App from "./App.vue";
import router from "./router";

const app = createApp(App);
app.use(createPinia());
app.use(router);
app.use(ElementPlus, { locale: zhCn });

// 在 Pinia 注册到 app 之后立即同步主题到 <html>，避免首屏闪烁
import { useSettings } from "./stores/settings";
const settingsStore = useSettings();
settingsStore.applyTheme(settingsStore.theme);

app.mount("#app");

// Vue 挂载完成后立刻移除启动 loader（避免在主界面上叠加额外 DOM）
// 关键：使用 requestAnimationFrame x2 确保浏览器至少绘制了一帧 Vue 内容，
// 然后再淡出 loader，用户看到的是连贯的从 loader → 主界面过渡，无白闪。
requestAnimationFrame(() => {
  requestAnimationFrame(() => {
    const loader = document.getElementById("cvault-boot-loader");
    if (loader) {
      loader.style.transition = "opacity 0.2s ease";
      loader.style.opacity = "0";
      window.setTimeout(() => {
        loader.remove();
      }, 220);
    }
  });
});