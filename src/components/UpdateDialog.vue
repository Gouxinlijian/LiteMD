<script setup>
import { computed } from 'vue'
import { useAppStore } from '../stores/app'
import { useI18n } from '../utils/i18n'
import { useUpdater } from '../composables/useUpdater'
import { isAndroid } from '../utils/platform'

const store = useAppStore()
const { t } = useI18n()
const { installUpdate, closeUpdateDialog } = useUpdater()

const downloading = computed(() => store.updateStatus === 'downloading')
const actionText = computed(() => {
  if (downloading.value) return t('updateDownloading')
  return isAndroid ? t('updateDownload') : t('updateNow')
})
</script>

<template>
  <div
    v-if="store.updateDialogOpen && store.updateInfo"
    class="settings-mask"
    @click.self="closeUpdateDialog"
  >
    <div class="settings-panel update-panel">
      <div class="settings-header">
        <span class="settings-title">{{ t('updateAvailable') }} v{{ store.updateInfo.version }}</span>
        <button class="icon-btn" :title="t('close')" :disabled="downloading" @click="closeUpdateDialog">✕</button>
      </div>

      <div class="settings-body">
        <p class="update-versions">
          {{ t('updateCurrentVersion') }} {{ store.appVersion || '-' }}
          <span class="update-arrow">→</span>
          <strong>{{ store.updateInfo.version }}</strong>
        </p>

        <pre v-if="store.updateInfo.notes" class="update-notes">{{ store.updateInfo.notes }}</pre>

        <p v-if="isAndroid" class="update-hint">{{ t('updateAndroidHint') }}</p>

        <div v-if="downloading" class="update-progress">
          <div class="progress-track">
            <div class="progress-fill" :style="{ width: store.updateProgress + '%' }"></div>
          </div>
          <span class="update-percent">{{ store.updateProgress }}%</span>
        </div>

        <p v-if="store.updateError" class="update-error">{{ store.updateError }}</p>
      </div>

      <div class="update-actions">
        <button class="small-btn" :disabled="downloading" @click="closeUpdateDialog">{{ t('updateLater') }}</button>
        <button class="primary-btn" :disabled="downloading" @click="installUpdate">{{ actionText }}</button>
      </div>
    </div>
  </div>
</template>
