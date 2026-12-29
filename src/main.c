#include <stdlib.h>
#include <stdio.h>
#include <string.h>

#include "bsp/board_api.h"
#include "tusb.h"

// Pure upstream TinyUSB 0.17.0 audio_test baseline (no PIO, silence only) for Windows hang bisect
static bool mute[CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX + 1];
static int16_t volume[CFG_TUD_AUDIO_FUNC_1_N_CHANNELS_TX + 1];
static uint32_t sampFreq;
static uint8_t clkValid;
static audio_control_range_4_n_t(1) sampleFreqRng;
static uint16_t silence_buf[(CFG_TUD_AUDIO_EP_SZ_IN - 2) / 2];

int main(void) {
    board_init();
    tud_init(BOARD_TUD_RHPORT);
    if (board_init_after_tusb) {
        board_init_after_tusb();
    }

    sampFreq = CFG_TUD_AUDIO_FUNC_1_SAMPLE_RATE;
    clkValid = 1;

    sampleFreqRng.wNumSubRanges = 1;
    sampleFreqRng.subrange[0].bMin = CFG_TUD_AUDIO_FUNC_1_SAMPLE_RATE;
    sampleFreqRng.subrange[0].bMax = CFG_TUD_AUDIO_FUNC_1_SAMPLE_RATE;
    sampleFreqRng.subrange[0].bRes = 0;

    while (1) {
        tud_task();
    }
}

bool tud_audio_set_req_entity_cb(uint8_t rhport, tusb_control_request_t const *p_request, uint8_t *pBuff) {
    (void)rhport;
    uint8_t channelNum = TU_U16_LOW(p_request->wValue);
    uint8_t ctrlSel    = TU_U16_HIGH(p_request->wValue);
    uint8_t entityID   = TU_U16_HIGH(p_request->wIndex);

    TU_VERIFY(p_request->bRequest == AUDIO_CS_REQ_CUR);

    if (entityID == 2) {
        switch (ctrlSel) {
            case AUDIO_FU_CTRL_MUTE:
                TU_VERIFY(p_request->wLength == sizeof(audio_control_cur_1_t));
                mute[channelNum] = ((audio_control_cur_1_t *)pBuff)->bCur;
                return true;

            case AUDIO_FU_CTRL_VOLUME:
                TU_VERIFY(p_request->wLength == sizeof(audio_control_cur_2_t));
                volume[channelNum] = ((audio_control_cur_2_t *)pBuff)->bCur;
                return true;

            default:
                return false;
        }
    }
    return false;
}

bool tud_audio_get_req_entity_cb(uint8_t rhport, tusb_control_request_t const *p_request) {
    uint8_t channelNum = TU_U16_LOW(p_request->wValue);
    uint8_t ctrlSel    = TU_U16_HIGH(p_request->wValue);
    uint8_t entityID   = TU_U16_HIGH(p_request->wIndex);

    if (entityID == 1) {
        if (ctrlSel == AUDIO_TE_CTRL_CONNECTOR) {
            audio_desc_channel_cluster_t ret;
            ret.bNrChannels = 1;
            ret.bmChannelConfig = (audio_channel_config_t)0;
            ret.iChannelNames = 0;
            return tud_audio_buffer_and_schedule_control_xfer(rhport, p_request, (void *)&ret, sizeof(ret));
        }
        return false;
    }

    if (entityID == 2) {
        switch (ctrlSel) {
            case AUDIO_FU_CTRL_MUTE:
                return tud_control_xfer(rhport, p_request, &mute[channelNum], 1);

            case AUDIO_FU_CTRL_VOLUME:
                if (p_request->bRequest == AUDIO_CS_REQ_CUR) {
                    return tud_control_xfer(rhport, p_request, &volume[channelNum], sizeof(volume[channelNum]));
                } else if (p_request->bRequest == AUDIO_CS_REQ_RANGE) {
                    audio_control_range_2_n_t(1) ret;
                    ret.wNumSubRanges = 1;
                    ret.subrange[0].bMin = -90;
                    ret.subrange[0].bMax = 90;
                    ret.subrange[0].bRes = 1;
                    return tud_audio_buffer_and_schedule_control_xfer(rhport, p_request, (void *)&ret, sizeof(ret));
                }
                return false;

            default:
                return false;
        }
    }

    if (entityID == 4) {
        switch (ctrlSel) {
            case AUDIO_CS_CTRL_SAM_FREQ:
                if (p_request->bRequest == AUDIO_CS_REQ_CUR) {
                    return tud_control_xfer(rhport, p_request, &sampFreq, sizeof(sampFreq));
                } else if (p_request->bRequest == AUDIO_CS_REQ_RANGE) {
                    return tud_control_xfer(rhport, p_request, &sampleFreqRng, sizeof(sampleFreqRng));
                }
                return false;

            case AUDIO_CS_CTRL_CLK_VALID:
                return tud_control_xfer(rhport, p_request, &clkValid, sizeof(clkValid));

            default:
                return false;
        }
    }

    return false;
}

bool tud_audio_tx_done_pre_load_cb(uint8_t rhport, uint8_t itf, uint8_t ep_in, uint8_t cur_alt_setting) {
    (void)rhport; (void)itf; (void)ep_in; (void)cur_alt_setting;
    tud_audio_write((uint8_t *)silence_buf, CFG_TUD_AUDIO_EP_SZ_IN - 2);
    return true;
}