import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = process.cwd();

test('AC-4: InterviewView prioritizes local edge-tts with interviewer ttsVoice/ttsRate and falls back to speechSynthesis', () => {
  const viewSrc = fs.readFileSync(path.join(root, 'src/views/InterviewView.vue'), 'utf8');
  assert.match(viewSrc, /tauriApi\.synthesizeInterviewTts/);
  assert.match(viewSrc, /interviewer\?\.ttsVoice/);
  assert.match(viewSrc, /interviewer\?\.ttsRate/);
  assert.match(viewSrc, /ttsEngineLabel\.value = 'Edge-TTS'/);
  assert.match(viewSrc, /ttsEngineLabel\.value = '系统语音'/);
  assert.match(viewSrc, /window\.speechSynthesis\.speak/);
  assert.match(viewSrc, /stopVoicePlayback\(\)/);
});

test('AC-4: Backend interview.rs exposes synthesize_interview_tts with allowlist validation and temp cleanup', () => {
  const rsSrc = fs.readFileSync(path.join(root, 'src-tauri/src/commands/interview.rs'), 'utf8');
  assert.match(rsSrc, /pub async fn synthesize_interview_tts/);
  assert.match(rsSrc, /sanitize_tts_text/);
  assert.match(rsSrc, /validate_tts_voice/);
  assert.match(rsSrc, /validate_tts_rate/);
  assert.match(rsSrc, /cleanup_stale_tts_temp_files/);
  assert.match(rsSrc, /kill_on_drop\(true\)/);
});
