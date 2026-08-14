<template>
  <div class="cvault-view settings-view">
    <div class="cvault-table settings-table">
      <el-form label-width="170px" style="max-width: 760px; padding: 8px 16px;">

        <div class="section-title">外观主题</div>

        <el-form-item label="主题颜色">
          <div class="control-row">
            <el-radio-group v-model="settings.theme">
              <el-radio-button label="light">浅色（默认）</el-radio-button>
              <el-radio-button label="dark">深色</el-radio-button>
            </el-radio-group>
            <span class="hint">切换后立即生效，下次打开自动恢复</span>
          </div>
        </el-form-item>

        <div class="section-title">线程</div>

        <el-form-item label="默认线程数">
          <div class="control-row">
            <el-input-number v-model="settings.threads" :min="1" :max="64" :step="1" />
            <span class="hint">对加密文件、加密文件夹、解密均生效（并行任务数）</span>
          </div>
        </el-form-item>

        <div class="section-title">说明</div>
        <ul class="desc">
          <li>加密算法：AES-256-GCM（认证加密，抗篡改）。</li>
          <li>压缩算法：Zstandard（zstd），压缩级别 1-22（仅对文件夹加密生效）。</li>
          <li>密码安全：仅在本机保存到密码池，不上传任何后端。</li>
          <li>删除源文件、输出路径、压缩级别、密码等状态栏设置均已自动记忆，下次打开时直接使用。</li>
        </ul>
      </el-form>
    </div>
  </div>
</template>

<script setup lang="ts">
import { useSettings } from '../stores/settings';
const settings = useSettings();
</script>

<style scoped>
.settings-view { display: flex; flex-direction: column; height: 100%; }
.settings-table { flex: 1; min-height: 0; overflow: auto; }

.section-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--cv-primary);
  margin: 10px 0 6px;
  padding-left: 6px;
  border-left: 3px solid var(--cv-primary);
  line-height: 1;
  transition: color 0.25s ease, border-color 0.25s ease;
}

.control-row {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
  width: 100%;
}

.hint {
  font-size: 12px;
  color: var(--cv-text-secondary);
  transition: color 0.25s ease;
}

.desc {
  list-style: disc;
  margin: 0 0 12px 24px;
  color: var(--cv-text-secondary);
  font-size: 13px;
  line-height: 1.7;
  transition: color 0.25s ease;
}
</style>