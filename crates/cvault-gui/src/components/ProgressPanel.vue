<template>
  <div class="progress-panel">
    <el-progress :percentage="progress" :color="progressColor" :status="progressStatus" />
    <p class="progress-text">{{ statusText }}</p>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{
  progress: number;
  status: "idle" | "processing" | "done" | "error";
}>();

const progressColor = computed(() => {
  switch (props.status) {
    case "processing": return "#409eff";
    case "done": return "#67c23a";
    case "error": return "#f56c6c";
    default: return "#909399";
  }
});

const progressStatus = computed(() => {
  if (props.status === "done") return "success";
  if (props.status === "error") return "exception";
  return "";
});

const statusText = computed(() => {
  switch (props.status) {
    case "processing": return "处理中...";
    case "done": return "完成";
    case "error": return "失败";
    default: return "";
  }
});
</script>

<style scoped>
.progress-panel { margin-top: 20px; padding: 20px; background: #f5f7fa; border-radius: 8px; }
.progress-text { margin-top: 8px; text-align: center; font-size: 14px; color: #606266; }
</style>
