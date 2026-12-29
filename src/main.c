#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <math.h>

#include "pico/stdlib.h"
#include "hardware/pio.h"
#include "hardware/gpio.h"
#include "hardware/clocks.h"
#include "tusb.h"

#include "i2s_in.pio.h"

//--------------------------------------------------------------------+
// Pin Mapping (RP2040 Pico mini / 2MB QSPI Flash, zero-solder headers)
//--------------------------------------------------------------------+
#define PIN_I2S_LR      2   // GP2 (Right #3) driven LOW -> Left channel select
#define PIN_I2S_SD      4   // GP4 (Right #5) <- INMP441 SD
#define PIN_I2S_SCK     5   // GP5 (Right #6) -> INMP441 SCK (BCLK)
                            // GP6 (Right #7) -> INMP441 WS  (LRCLK = SCK + 1)

#define SAMPLE_RATE         CFG_TUD_AUDIO_FUNC_1_SAMPLE_RATE
#define SAMPLES_PER_FRAME   (SAMPLE_RATE / 1000)    // 48 samples / 1 ms USB frame

//--------------------------------------------------------------------+
// Audio state (default 0 dB bit-exact raw PCM; host slider -8..+32 dB)
// UAC2 volume unit is 1/256 dB (signed 16-bit integer).
//--------------------------------------------------------------------+
#define VOL_MIN_DB_Q8   (-8 * 256)
#define VOL_MAX_DB_Q8   (32 * 256)
#define VOL_RES_DB_Q8   (128)           // 0.5 dB step
#define GAIN_Q12_UNITY  (4096)          // 1.0x in Q12 fixed-point

static bool     mute[CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX + 1];
static int16_t  volume[CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX + 1];
static int32_t  gain_q12 = GAIN_Q12_UNITY;
static uint32_t sampFreq;
static uint8_t  clkValid;

static audio_control_range_2_n_t(1) volumeRng[CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX + 1];
static audio_control_range_4_n_t(1) sampleFreqRng;

static void update_gain(void) {
    int32_t total_q8 = (int32_t)volume[0] + (int32_t)volume[1];
    if (total_q8 < VOL_MIN_DB_Q8) total_q8 = VOL_MIN_DB_Q8;
    if (total_q8 > VOL_MAX_DB_Q8) total_q8 = VOL_MAX_DB_Q8;
    if (total_q8 == 0) {
        gain_q12 = GAIN_Q12_UNITY;
    } else {
        float db = (float)total_q8 / 256.0f;
        float lin = powf(10.0f, db / 20.0f);
        gain_q12 = (int32_t)(lin * (float)GAIN_Q12_UNITY + 0.5f);
    }
}

static PIO  i2s_pio = pio0;
static uint i2s_sm  = 0;

// Lock-free single-core ring buffer (power of 2 size)
#define RING_SIZE       512u
#define RING_MASK       (RING_SIZE - 1u)
static int32_t  pcm_ring[RING_SIZE];
static uint32_t ring_w = 0;
static uint32_t ring_r = 0;

static int32_t  frame_buf[SAMPLES_PER_FRAME];   // 48 * 4 = 192 bytes exact

static inline uint32_t ring_count(void) {
    return (ring_w - ring_r) & RING_MASK;
}

static void drain_i2s_task(void) {
    static uint32_t word_idx = 0;

    while (!pio_sm_is_rx_fifo_empty(i2s_pio, i2s_sm)) {
        uint32_t raw = pio_sm_get(i2s_pio, i2s_sm);
        // Word 0 pushed by i2s_in.pio is Right; Word 1 is Left; alternates forever.
        if ((word_idx & 1u) == 1u) {
            int32_t sample;
            if (mute[0] || mute[1]) {
                sample = 0;
            } else if (gain_q12 == GAIN_Q12_UNITY) {
                sample = (int32_t)(raw & 0xFFFFFF00u);
            } else {
                int32_t s24 = (int32_t)(raw & 0xFFFFFF00u) >> 8;
                int64_t scaled = ((int64_t)s24 * (int64_t)gain_q12) >> 12;
                if (scaled >  8388607) scaled =  8388607;
                if (scaled < -8388608) scaled = -8388608;
                sample = (int32_t)((uint32_t)scaled << 8);
            }

            if (ring_count() < RING_MASK) {
                pcm_ring[ring_w & RING_MASK] = sample;
                ring_w++;
            } else {
                // Drop oldest sample to stay low-latency
                ring_r++;
                pcm_ring[ring_w & RING_MASK] = sample;
                ring_w++;
            }
        }
        word_idx++;
    }
}

//--------------------------------------------------------------------+
// Main
//--------------------------------------------------------------------+
int main(void) {
    // 1. Force INMP441 L/R pin LOW (0 V) via GP2 so no GND splice is needed
    gpio_init(PIN_I2S_LR);
    gpio_set_dir(PIN_I2S_LR, GPIO_OUT);
    gpio_put(PIN_I2S_LR, 0);

    // Keep SD cleanly pulled low when no microphone is connected
    gpio_pull_down(PIN_I2S_SD);

    // 2. Initialize USB audio control state
    sampFreq = SAMPLE_RATE;
    clkValid = 1;

    sampleFreqRng.wNumSubRanges = 1;
    sampleFreqRng.subrange[0].bMin = SAMPLE_RATE;
    sampleFreqRng.subrange[0].bMax = SAMPLE_RATE;
    sampleFreqRng.subrange[0].bRes = 0;

    for (size_t i = 0; i <= CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX; i++) {
        mute[i] = false;
        volume[i] = 0;
        volumeRng[i].wNumSubRanges = 1;
        volumeRng[i].subrange[0].bMin = VOL_MIN_DB_Q8;
        volumeRng[i].subrange[0].bMax = VOL_MAX_DB_Q8;
        volumeRng[i].subrange[0].bRes = VOL_RES_DB_Q8;
    }
    update_gain();

    // 3. Initialize PIO I2S master receiver (GP4=SD, GP5=SCK, GP6=WS)
    uint offset = pio_add_program(i2s_pio, &i2s_in_program);
    i2s_in_program_init(i2s_pio, i2s_sm, offset, PIN_I2S_SD, PIN_I2S_SCK, SAMPLE_RATE);
    pio_sm_set_enabled(i2s_pio, i2s_sm, true);

    // 4. Initialize TinyUSB device stack (NO LED touched on GP16)
    tud_init(0);

    while (1) {
        tud_task();
        drain_i2s_task();
    }
}

//--------------------------------------------------------------------+
// TinyUSB Audio Class Callbacks (UAC2)
//--------------------------------------------------------------------+
bool tud_audio_set_req_ep_cb(uint8_t rhport, tusb_control_request_t const *p_request, uint8_t *pBuff) {
    (void)rhport;
    (void)p_request;
    (void)pBuff;
    return false;
}

bool tud_audio_set_req_itf_cb(uint8_t rhport, tusb_control_request_t const *p_request, uint8_t *pBuff) {
    (void)rhport;
    (void)p_request;
    (void)pBuff;
    return false;
}

bool tud_audio_set_req_entity_cb(uint8_t rhport, tusb_control_request_t const *p_request, uint8_t *pBuff) {
    (void)rhport;

    uint8_t channelNum  = TU_U16_LOW(p_request->wValue);
    uint8_t ctrlSel     = TU_U16_HIGH(p_request->wValue);
    uint8_t entityID    = TU_U16_HIGH(p_request->wIndex);

    // Feature Unit (ID 2)
    if (entityID == 2) {
        switch (ctrlSel) {
            case AUDIO_FU_CTRL_MUTE:
                TU_VERIFY(p_request->wLength == sizeof(audio_control_cur_1_t));
                if (channelNum <= CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX) {
                    mute[channelNum] = ((audio_control_cur_1_t *)pBuff)->bCur;
                    return true;
                }
                break;

            case AUDIO_FU_CTRL_VOLUME:
                TU_VERIFY(p_request->wLength == sizeof(audio_control_cur_2_t));
                if (channelNum <= CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX) {
                    volume[channelNum] = ((audio_control_cur_2_t *)pBuff)->bCur;
                    update_gain();
                    return true;
                }
                break;

            default:
                break;
        }
    }

    // Clock Source (ID 4)
    if (entityID == 4 && ctrlSel == AUDIO_CS_CTRL_SAM_FREQ) {
        TU_VERIFY(p_request->wLength == sizeof(audio_control_cur_4_t));
        uint32_t reqFreq = ((audio_control_cur_4_t *)pBuff)->bCur;
        if (reqFreq == SAMPLE_RATE) {
            sampFreq = reqFreq;
            return true;
        }
    }

    return false;
}

bool tud_audio_get_req_ep_cb(uint8_t rhport, tusb_control_request_t const *p_request) {
    (void)rhport;
    (void)p_request;
    return false;
}

bool tud_audio_get_req_itf_cb(uint8_t rhport, tusb_control_request_t const *p_request) {
    (void)rhport;
    (void)p_request;
    return false;
}

bool tud_audio_get_req_entity_cb(uint8_t rhport, tusb_control_request_t const *p_request) {
    uint8_t channelNum  = TU_U16_LOW(p_request->wValue);
    uint8_t ctrlSel     = TU_U16_HIGH(p_request->wValue);
    uint8_t entityID    = TU_U16_HIGH(p_request->wIndex);

    // Input Terminal (ID 1)
    if (entityID == 1 && ctrlSel == AUDIO_TE_CTRL_CONNECTOR) {
        audio_desc_channel_cluster_t ret = {
            .bNrChannels = CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX,
            .bmChannelConfig = AUDIO_CHANNEL_CONFIG_FRONT_LEFT,
            .iChannelNames = 0
        };
        return tud_audio_buffer_and_schedule_control_xfer(rhport, p_request, (void *)&ret, sizeof(ret));
    }

    // Feature Unit (ID 2)
    if (entityID == 2) {
        switch (ctrlSel) {
            case AUDIO_FU_CTRL_MUTE:
                if (channelNum <= CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX) {
                    return tud_audio_buffer_and_schedule_control_xfer(rhport, p_request, &mute[channelNum], 1);
                }
                break;

            case AUDIO_FU_CTRL_VOLUME:
                if (channelNum <= CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX) {
                    if (p_request->bRequest == AUDIO_CS_REQ_CUR) {
                        return tud_audio_buffer_and_schedule_control_xfer(rhport, p_request, &volume[channelNum], sizeof(volume[channelNum]));
                    } else if (p_request->bRequest == AUDIO_CS_REQ_RANGE) {
                        return tud_audio_buffer_and_schedule_control_xfer(rhport, p_request, &volumeRng[channelNum], sizeof(volumeRng[channelNum]));
                    }
                }
                break;

            default:
                break;
        }
    }

    // Clock Source (ID 4)
    if (entityID == 4) {
        if (ctrlSel == AUDIO_CS_CTRL_SAM_FREQ) {
            if (p_request->bRequest == AUDIO_CS_REQ_CUR) {
                return tud_audio_buffer_and_schedule_control_xfer(rhport, p_request, &sampFreq, sizeof(sampFreq));
            } else if (p_request->bRequest == AUDIO_CS_REQ_RANGE) {
                return tud_audio_buffer_and_schedule_control_xfer(rhport, p_request, &sampleFreqRng, sizeof(sampleFreqRng));
            }
        } else if (ctrlSel == AUDIO_CS_CTRL_CLK_VALID) {
            return tud_audio_buffer_and_schedule_control_xfer(rhport, p_request, &clkValid, sizeof(clkValid));
        }
    }

    return false;
}

// Called once per 1 ms USB frame when host is streaming (alt setting 1).
// Always writes exact 192 bytes (48 samples * 4 bytes) <= EP_IN_SZ_MAX (196).
bool tud_audio_tx_done_pre_load_cb(uint8_t rhport, uint8_t itf, uint8_t ep_in, uint8_t cur_alt_setting) {
    (void)rhport;
    (void)itf;
    (void)ep_in;
    (void)cur_alt_setting;

    for (uint32_t i = 0; i < SAMPLES_PER_FRAME; i++) {
        if (ring_count() > 0) {
            frame_buf[i] = pcm_ring[ring_r & RING_MASK];
            ring_r++;
        } else {
            frame_buf[i] = 0;
        }
    }

    tud_audio_write(frame_buf, (uint16_t)(SAMPLES_PER_FRAME * sizeof(int32_t)));
    return true;
}

bool tud_audio_tx_done_post_load_cb(uint8_t rhport, uint16_t n_bytes_copied, uint8_t itf, uint8_t ep_in, uint8_t cur_alt_setting) {
    (void)rhport;
    (void)n_bytes_copied;
    (void)itf;
    (void)ep_in;
    (void)cur_alt_setting;
    return true;
}