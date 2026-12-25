/*
 * Goodix Milan (GF5288) driver for libfprint
 *
 * Reverse-Engineered from Dell Windows Driver (milanFusb.dll)
 * Supports Goodix GF5288 (VID 0x27C6, PID 0x5301) on USB Interface 1
 *
 * Copyright (C) 2026
 *
 * This library is free software; you can redistribute it and/or
 * modify it under the terms of the GNU Lesser General Public
 * License as published by the Free Software Foundation; either
 * version 2.1 of the License, or (at your option) any later version.
 */

#define FP_COMPONENT "goodixmilan"
#include "fpi-log.h"

#include "drivers_api.h"
#include <math.h>

#define GOODIX_VID 0x27C6
#define GOODIX_PID 0x5301

#define FRAME_WIDTH  108
#define FRAME_HEIGHT 88
#define TOTAL_PIXELS (FRAME_WIDTH * FRAME_HEIGHT)  /* 9504 */
#define BEZEL_MARGIN 6

#define EP_BULK_OUT (0x03 | FPI_USB_ENDPOINT_OUT)
#define EP_BULK_IN  (0x81 | FPI_USB_ENDPOINT_IN)

#define USB_FRAME_SIZE 64
#define WIRE_PAYLOAD_SIZE 14266  /* 5 header + 14256 pixels + 4 crc + 1 checksum */
#define WIRE_PACKED_PIXELS 14256

#define DEFAULT_TIMEOUT 1000
#define FINGER_SETTLE_DELAY_MS 150

/* 256-byte hardware configuration blob for Goodix GF5288 (MilanF 0x2202) */
static const guint8 milanf_config_blob[256] = {
    0x08, 0x11, 0x54, 0x65, 0x24, 0x89, 0x24, 0xad, 0x1c, 0xc9, 0x1c, 0xe5, 0x04, 0xe9, 0x04, 0xed,
    0x13, 0xba, 0x00, 0x01, 0x00, 0xca, 0x00, 0x07, 0x00, 0x84, 0x00, 0x80, 0x81, 0x86, 0x00, 0x80,
    0x8c, 0x88, 0x00, 0x80, 0x97, 0x8a, 0x00, 0x80, 0xb0, 0x8c, 0x00, 0x80, 0x86, 0x8e, 0x00, 0x80,
    0x8c, 0x90, 0x00, 0x80, 0xa0, 0x92, 0x00, 0x80, 0xb3, 0x94, 0x00, 0x80, 0x84, 0x96, 0x00, 0x80,
    0x88, 0x98, 0x00, 0x80, 0xa0, 0x9a, 0x00, 0x80, 0xb8, 0x56, 0x00, 0x08, 0x28, 0x58, 0x00, 0x48,
    0x00, 0x70, 0x00, 0x01, 0x00, 0x72, 0x00, 0x78, 0x56, 0x74, 0x00, 0x34, 0x12, 0x26, 0x00, 0x00,
    0x12, 0xd0, 0x00, 0x00, 0x00, 0x20, 0x01, 0x02, 0x04, 0x20, 0x00, 0x10, 0x40, 0x22, 0x00, 0x01,
    0x20, 0x24, 0x00, 0x32, 0x00, 0x80, 0x00, 0x01, 0x04, 0x5c, 0x00, 0x80, 0x00, 0x28, 0x02, 0x00,
    0x00, 0x2a, 0x02, 0x00, 0x00, 0x82, 0x00, 0x80, 0x15, 0x20, 0x01, 0x82, 0x04, 0x20, 0x00, 0x10,
    0x40, 0x22, 0x00, 0x01, 0x20, 0x24, 0x00, 0x14, 0x00, 0x80, 0x00, 0x01, 0x04, 0x5c, 0x00, 0x00,
    0x01, 0x28, 0x02, 0x00, 0x00, 0x2a, 0x02, 0x00, 0x00, 0x82, 0x00, 0x80, 0x15, 0x20, 0x01, 0x08,
    0x04, 0x22, 0x00, 0x10, 0x08, 0x80, 0x00, 0x01, 0x00, 0x5c, 0x00, 0x80, 0x00, 0x28, 0x02, 0x00,
    0x00, 0x2a, 0x02, 0x00, 0x00, 0x82, 0x00, 0x80, 0x15, 0x20, 0x01, 0x08, 0x04, 0x5c, 0x00, 0x80,
    0x00, 0x50, 0x00, 0x01, 0x05, 0x52, 0x00, 0x08, 0x00, 0x54, 0x00, 0x10, 0x01, 0x28, 0x02, 0x00,
    0x00, 0x2a, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x6b, 0x9f
};

/* Sequential State Machine steps for device initialization */
enum {
    INIT_NOP,
    INIT_RESET_1,
    INIT_GET_VERSION,
    INIT_REG_WRITE_1,
    INIT_REG_READ_1,
    INIT_REG_WRITE_2,
    INIT_RESET_2,
    INIT_GET_CHIP_ID,
    INIT_UPLOAD_CONFIG,
    INIT_NUM_STATES,
};

struct _FpiDeviceGoodixMilan
{
    FpImageDevice parent;

    FpiSsm       *ssm;
    gboolean      initialized;
    gboolean      deactivating;
    GByteArray   *rx_buf;
    size_t        expected_bytes;
    guint         config_frame_idx;
    GPtrArray    *config_frames;
    FpiImageDeviceState dev_state;
    GSource      *rearm_source;
    GSource      *finger_off_source;
    gboolean      waiting_settle;
    FpImage      *pending_img;
    gdouble       pending_mean;
    gdouble       pending_std;
    gdouble       pending_diff;
};

G_DECLARE_FINAL_TYPE (FpiDeviceGoodixMilan, fpi_device_goodixmilan, FPI, DEVICE_GOODIXMILAN, FpImageDevice);
G_DEFINE_TYPE (FpiDeviceGoodixMilan, fpi_device_goodixmilan, FP_TYPE_IMAGE_DEVICE);

/* Protocol checksum calculation */
static guint8
goodix_checksum (guint8 header, const guint8 *payload, gsize len)
{
    gsize length = len + 1;
    guint32 total = header + (length & 0xFF) + ((length >> 8) & 0xFF);
    for (gsize i = 0; i < len; i++)
        total += payload[i];
    return (guint8)((0xAA - (total & 0xFF)) & 0xFF);
}

/* Encode commands into multiple 64-byte USB frames */
static GPtrArray *
goodix_encode_command (guint8 cmd0, guint8 cmd1, const guint8 *payload, gsize len)
{
    guint8 header = ((cmd0 << 3) | (cmd1 & 7)) * 2;
    guint16 length = (guint16)(len + 1);
    guint8 crc = goodix_checksum (header, payload, len);

    GByteArray *full = g_byte_array_new ();
    g_byte_array_append (full, &header, 1);
    guint8 len_bytes[2] = { (guint8)(length & 0xFF), (guint8)((length >> 8) & 0xFF) };
    g_byte_array_append (full, len_bytes, 2);
    if (len > 0)
        g_byte_array_append (full, payload, len);
    g_byte_array_append (full, &crc, 1);

    GPtrArray *frames = g_ptr_array_new_with_free_func (g_free);

    /* First frame: 3-byte header + up to 61 data bytes */
    guint8 *frame0 = g_malloc0 (USB_FRAME_SIZE);
    gsize chunk0_len = MIN (full->len, (guint)USB_FRAME_SIZE);
    memcpy (frame0, full->data, chunk0_len);
    g_ptr_array_add (frames, frame0);

    /* Subsequent frames: 1-byte continuation header (header | 1) + 63 data bytes */
    gsize offset = USB_FRAME_SIZE;
    while (offset < full->len)
    {
        guint8 *frame_cont = g_malloc0 (USB_FRAME_SIZE);
        frame_cont[0] = header | 1;
        gsize chunk_len = MIN (full->len - offset, (guint)(USB_FRAME_SIZE - 1));
        memcpy (&frame_cont[1], full->data + offset, chunk_len);
        g_ptr_array_add (frames, frame_cont);
        offset += (USB_FRAME_SIZE - 1);
    }

    g_byte_array_unref (full);
    return frames;
}

/* LFSR Stream Cipher step decompiled from sub_18000e124 in milanFusb.dll */
static guint16
lfsr_step (guint32 *state)
{
    guint32 r11 = *state;
    guint32 r10 = r11 >> 1;
    guint32 edx = r11 >> 15;
    guint32 r8 = r11 >> 7;
    guint32 r9 = r10 ^ r11;

    guint32 eax = (edx & 0x2000) | (r11 & 0x1000000);
    edx = (edx ^ r11) & 0x4000;
    eax = (eax >> 1) | (r11 & 0x20000);
    eax = (eax >> 2) | (r11 & 0x1000);

    guint32 ecx = (r8 ^ r11) & 0x80000;
    eax = (eax >> 3) | ecx;
    eax = (eax >> 1) | edx;
    eax = (eax >> 2) | (r11 & 0x2000);

    edx = r11 >> 16;
    eax = (eax >> 1) | (((r11 >> 14) ^ r11) & 0x200);
    eax = (eax >> 1) | (r9 & 0x40);
    eax |= (r11 & 0x20);

    edx = (edx ^ (r11 << 3)) & 0x4000;
    eax = (eax >> 1) | edx;

    edx = ((r11 >> 9) ^ (r11 << 8)) & 0x800;
    eax |= edx;

    edx = ((r11 >> 20) ^ (r11 * 2)) & 0x4;
    eax |= edx;

    ecx = ((r11 << 6) ^ r8) & 0x100;
    eax |= ecx;

    ecx = (r11 & 0x100) << 7;
    eax |= ecx;

    guint32 r9_bit = (r9 >> 30) & 1;
    eax = (eax & 0xFFFF) | (r11 & 1);

    guint16 stack8 = eax & 0xFFFF;
    ecx = (r11 >> 10) & 0xFF;
    guint32 r9_new = (r9_bit ^ ecx ^ (r11 & 0xFF)) & 1;
    guint32 r9_full = (r9_new << 31) | r10;

    guint32 r8_mul = (stack8 & 0xFF) * 0x100;
    guint32 eax_hi = (eax >> 8) & 0xFF;
    guint16 result = (guint16)((eax_hi + r8_mul) & 0xFFFF);

    *state = r9_full;
    return result;
}

/* In-place LFSR descrambler */
static void
goodix_descramble (guint8 *packed_bytes, gsize len, guint32 seed)
{
    guint32 state = seed;
    guint16 *words = (guint16 *)packed_bytes;
    gsize word_count = len / 2;

    for (gsize i = 0; i < word_count; i++)
    {
        guint16 key = lfsr_step (&state);
        words[i] ^= key;
    }
}

/* 12-bit unpacking algorithm from milanFusb.dll sub_18000cca8 */
static void
goodix_unpack_12bit (const guint8 *packed, guint16 *pixels)
{
    gsize p_idx = 0;
    for (gsize i = 0; i < WIRE_PACKED_PIXELS; i += 6)
    {
        const guint8 *s = &packed[i];
        pixels[p_idx++] = ((s[0] & 0x0F) << 8) | s[1];
        pixels[p_idx++] = (s[3] << 4) | (s[0] >> 4);
        pixels[p_idx++] = ((s[5] & 0x0F) << 8) | s[2];
        pixels[p_idx++] = (s[4] << 4) | (s[5] >> 4);
    }
}

/* Process unpacked 12-bit samples into an equalized 8-bit FpImage */
static FpImage *
goodix_process_frame (const guint16 *raw_samples, gdouble *out_mean, gdouble *out_std, gdouble *out_diff)
{
    gdouble row_means[FRAME_HEIGHT] = { 0 };
    gdouble col_means[FRAME_WIDTH] = { 0 };
    gdouble active_sum = 0.0;
    int active_cnt = 0;

    /* 1. Calculate row averages in active area */
    for (int y = BEZEL_MARGIN; y < FRAME_HEIGHT - BEZEL_MARGIN; y++)
    {
        gdouble sum = 0.0;
        for (int x = BEZEL_MARGIN; x < FRAME_WIDTH - BEZEL_MARGIN; x++)
        {
            sum += raw_samples[y * FRAME_WIDTH + x];
        }
        row_means[y] = sum / (FRAME_WIDTH - 2 * BEZEL_MARGIN);
    }

    /* 2. Calculate column averages of row-subtracted residual (2D FPN removal) */
    for (int x = BEZEL_MARGIN; x < FRAME_WIDTH - BEZEL_MARGIN; x++)
    {
        gdouble sum = 0.0;
        for (int y = BEZEL_MARGIN; y < FRAME_HEIGHT - BEZEL_MARGIN; y++)
        {
            sum += (raw_samples[y * FRAME_WIDTH + x] - row_means[y]);
            active_sum += raw_samples[y * FRAME_WIDTH + x];
            active_cnt++;
        }
        col_means[x] = sum / (FRAME_HEIGHT - 2 * BEZEL_MARGIN);
    }

    gdouble active_mean = active_cnt > 0 ? (active_sum / active_cnt) : 2300.0;

    /* 3. Compute 2D-equalized enhanced image and variance */
    gdouble *enhanced = g_malloc0 (TOTAL_PIXELS * sizeof (gdouble));
    gdouble e_min = 1e9, e_max = -1e9;
    gdouble var_sum = 0.0;

    for (int y = BEZEL_MARGIN; y < FRAME_HEIGHT - BEZEL_MARGIN; y++)
    {
        for (int x = BEZEL_MARGIN; x < FRAME_WIDTH - BEZEL_MARGIN; x++)
        {
            int idx = y * FRAME_WIDTH + x;
            gdouble val = (raw_samples[idx] - row_means[y]) - col_means[x];
            enhanced[idx] = val;
            if (val < e_min) e_min = val;
            if (val > e_max) e_max = val;
            var_sum += val * val;
        }
    }

    gdouble diff = MAX (1.0, e_max - e_min);
    gdouble std_dev = (active_cnt > 0) ? sqrt (var_sum / active_cnt) : 0.0;

    if (out_mean) *out_mean = active_mean;
    if (out_std)  *out_std  = std_dev;
    if (out_diff) *out_diff = diff;

    guint8 *norm_8bit = g_malloc0 (TOTAL_PIXELS);
    for (int y = BEZEL_MARGIN; y < FRAME_HEIGHT - BEZEL_MARGIN; y++)
    {
        for (int x = BEZEL_MARGIN; x < FRAME_WIDTH - BEZEL_MARGIN; x++)
        {
            int idx = y * FRAME_WIDTH + x;
            gdouble norm = ((enhanced[idx] - e_min) * 255.0) / diff;
            norm_8bit[idx] = (guint8)CLAMP (norm, 0.0, 255.0);
        }
    }
    g_free (enhanced);

    /* Upscale 2x to 216x176 using fast bilinear interpolation so NBIS mindtct extracts abundant minutiae */
    int new_w = FRAME_WIDTH * 2;
    int new_h = FRAME_HEIGHT * 2;
    FpImage *img = fp_image_new (new_w, new_h);
    img->ppmm = 19.685 * 2.0; /* Effective pixel density for upscaled frame */
    img->flags |= FPI_IMAGE_COLORS_INVERTED;

    for (int y = 0; y < new_h; y++)
    {
        float src_y = (float)y / 2.0f;
        int y0 = (int)src_y;
        int y1 = MIN (y0 + 1, FRAME_HEIGHT - 1);
        float dy = src_y - y0;

        for (int x = 0; x < new_w; x++)
        {
            float src_x = (float)x / 2.0f;
            int x0 = (int)src_x;
            int x1 = MIN (x0 + 1, FRAME_WIDTH - 1);
            float dx = src_x - x0;

            float p00 = norm_8bit[y0 * FRAME_WIDTH + x0];
            float p10 = norm_8bit[y0 * FRAME_WIDTH + x1];
            float p01 = norm_8bit[y1 * FRAME_WIDTH + x0];
            float p11 = norm_8bit[y1 * FRAME_WIDTH + x1];

            float val = (1.0f - dx) * (1.0f - dy) * p00 +
                        dx * (1.0f - dy) * p10 +
                        (1.0f - dx) * dy * p01 +
                        dx * dy * p11;
            img->data[y * new_w + x] = (guint8)CLAMP (val, 0.0f, 255.0f);
        }
    }

    g_free (norm_8bit);
    return img;
}

static void goodix_generic_write_cb (FpiUsbTransfer *transfer, FpDevice *device, gpointer user_data, GError *error);
static void goodix_stream_read_cb (FpiUsbTransfer *transfer, FpDevice *dev, gpointer user_data, GError *error);
static void goodix_rearm_idle (FpDevice *dev, gpointer user_data G_GNUC_UNUSED);
static GCancellable *goodix_get_cancellable (FpDevice *dev);

static GCancellable *
goodix_get_cancellable (FpDevice *dev)
{
    if (fpi_device_get_current_action (dev) == FPI_DEVICE_ACTION_NONE)
        return NULL;
    return fpi_device_get_cancellable (dev);
}

static void
goodix_rearm_idle (FpDevice *dev, gpointer user_data G_GNUC_UNUSED)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);
    self->rearm_source = NULL;

    if (self->expected_bytes > 0)
        return;

    if (self->dev_state != FPI_IMAGE_DEVICE_STATE_AWAIT_FINGER_ON &&
        self->dev_state != FPI_IMAGE_DEVICE_STATE_AWAIT_FINGER_OFF)
        return;

    GPtrArray *frames = goodix_encode_command (2, 0, (const guint8 *)"\x01\x00", 2);
    guint8 *chunk = g_ptr_array_index (frames, 0);

    FpiUsbTransfer *arm_tf = fpi_usb_transfer_new (dev);
    fpi_usb_transfer_fill_bulk_full (arm_tf, EP_BULK_OUT, g_memdup2 (chunk, USB_FRAME_SIZE), USB_FRAME_SIZE, g_free);
    fpi_usb_transfer_submit (arm_tf, DEFAULT_TIMEOUT, NULL, goodix_generic_write_cb, NULL);
    g_ptr_array_unref (frames);

    FpiUsbTransfer *next_tf = fpi_usb_transfer_new (dev);
    fpi_usb_transfer_fill_bulk (next_tf, EP_BULK_IN, USB_FRAME_SIZE);
    fpi_usb_transfer_submit (next_tf, 0, goodix_get_cancellable (dev), goodix_stream_read_cb, NULL);
}


/* -------------------------------------------------------------------------- */
/* Device Lifecycle & USB Callbacks                                           */
/* -------------------------------------------------------------------------- */

/* Generic callback for non-SSM write transfers */
static void
goodix_generic_write_cb (FpiUsbTransfer *transfer, FpDevice *device,
                         gpointer user_data, GError *error)
{
    g_message ("Goodix: generic write transfer completed: error=%s", error ? error->message : "none");
    if (error)
    {
        if (!g_error_matches (error, G_IO_ERROR, G_IO_ERROR_CANCELLED))
            fp_warn ("Generic write transfer completed with error: %s", error->message);
        g_error_free (error);
    }
}

static void
goodix_drain_cb (FpiUsbTransfer *transfer, FpDevice *dev, gpointer user_data, GError *error)
{
    if (error)
    {
        /* Buffer is drained (timeout or error), advance SSM */
        g_clear_error (&error);
        if (transfer->ssm)
            fpi_ssm_next_state (transfer->ssm);
        return;
    }

    /* There was still data in the buffer, keep draining! */
    FpiUsbTransfer *drain_tf = fpi_usb_transfer_new (dev);
    drain_tf->ssm = transfer->ssm;
    fpi_usb_transfer_fill_bulk (drain_tf, EP_BULK_IN, USB_FRAME_SIZE);
    fpi_usb_transfer_submit (drain_tf, 50, fpi_device_get_cancellable (dev), goodix_drain_cb, NULL);
}

static void
goodix_write_single_cb (FpiUsbTransfer *transfer, FpDevice *dev, gpointer user_data, GError *error)
{
    if (error)
    {
        if (transfer->ssm)
            fpi_ssm_mark_failed (transfer->ssm, error);
        else
            g_error_free (error);
        return;
    }

    /* Drain response on EP_BULK_IN */
    FpiUsbTransfer *drain_tf = fpi_usb_transfer_new (dev);
    drain_tf->ssm = transfer->ssm;
    fpi_usb_transfer_fill_bulk (drain_tf, EP_BULK_IN, USB_FRAME_SIZE);
    fpi_usb_transfer_submit (drain_tf, 100, fpi_device_get_cancellable (dev), goodix_drain_cb, NULL);
}

static void
goodix_send_cmd_ssm (FpiSsm *ssm, FpDevice *dev, guint8 cmd0, guint8 cmd1, const guint8 *payload, gsize len)
{
    GPtrArray *frames = goodix_encode_command (cmd0, cmd1, payload, len);
    guint8 *first_frame = g_ptr_array_index (frames, 0);

    FpiUsbTransfer *transfer = fpi_usb_transfer_new (dev);
    transfer->ssm = ssm;
    fpi_usb_transfer_fill_bulk_full (transfer, EP_BULK_OUT, g_memdup2 (first_frame, USB_FRAME_SIZE), USB_FRAME_SIZE, g_free);
    fpi_usb_transfer_submit (transfer, DEFAULT_TIMEOUT, fpi_device_get_cancellable (dev), goodix_write_single_cb, NULL);

    g_ptr_array_unref (frames);
}

static void
goodix_config_chunk_cb (FpiUsbTransfer *transfer, FpDevice *dev, gpointer user_data, GError *error)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);

    if (error)
    {
        if (transfer->ssm)
            fpi_ssm_mark_failed (transfer->ssm, error);
        return;
    }

    self->config_frame_idx++;
    if (self->config_frame_idx < self->config_frames->len)
    {
        guint8 *chunk = g_ptr_array_index (self->config_frames, self->config_frame_idx);
        FpiUsbTransfer *next_tf = fpi_usb_transfer_new (dev);
        next_tf->ssm = transfer->ssm;
        fpi_usb_transfer_fill_bulk_full (next_tf, EP_BULK_OUT, g_memdup2 (chunk, USB_FRAME_SIZE), USB_FRAME_SIZE, g_free);
        fpi_usb_transfer_submit (next_tf, DEFAULT_TIMEOUT, fpi_device_get_cancellable (dev), goodix_config_chunk_cb, NULL);
    }
    else
    {
        g_ptr_array_unref (self->config_frames);
        self->config_frames = NULL;
        self->config_frame_idx = 0;

        /* Drain response on EP_BULK_IN */
        FpiUsbTransfer *drain_tf = fpi_usb_transfer_new (dev);
        drain_tf->ssm = transfer->ssm;
        fpi_usb_transfer_fill_bulk (drain_tf, EP_BULK_IN, USB_FRAME_SIZE);
        fpi_usb_transfer_submit (drain_tf, 200, fpi_device_get_cancellable (dev), goodix_drain_cb, NULL);
    }
}

static void
goodix_init_ssm_state (FpiSsm *ssm, FpDevice *dev)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);

    switch (fpi_ssm_get_cur_state (ssm))
    {
    case INIT_NOP:
        {
            guint8 payload[] = { 0x00, 0x00 };
            goodix_send_cmd_ssm (ssm, dev, 0, 0, payload, sizeof (payload));
        }
        break;

    case INIT_RESET_1:
        {
            guint8 payload[] = { 0x05, 0x14 };
            goodix_send_cmd_ssm (ssm, dev, 10, 1, payload, sizeof (payload));
        }
        break;

    case INIT_GET_VERSION:
        {
            guint8 payload[] = { 0x00, 0x00 };
            goodix_send_cmd_ssm (ssm, dev, 10, 4, payload, sizeof (payload));
        }
        break;

    case INIT_REG_WRITE_1:
        {
            guint8 payload[] = { 0x00, 0x08, 0x00, 0x10, 0x10 };
            goodix_send_cmd_ssm (ssm, dev, 8, 0, payload, sizeof (payload));
        }
        break;

    case INIT_REG_READ_1:
        {
            guint8 payload[] = { 0x00, 0x06, 0x00, 0x02, 0x00 };
            goodix_send_cmd_ssm (ssm, dev, 8, 1, payload, sizeof (payload));
        }
        break;

    case INIT_REG_WRITE_2:
        {
            guint8 payload[] = { 0x00, 0x08, 0x00, 0x11, 0x11 };
            goodix_send_cmd_ssm (ssm, dev, 8, 0, payload, sizeof (payload));
        }
        break;

    case INIT_RESET_2:
        {
            guint8 payload[] = { 0x05, 0x14 };
            goodix_send_cmd_ssm (ssm, dev, 10, 1, payload, sizeof (payload));
        }
        break;

    case INIT_GET_CHIP_ID:
        {
            guint8 payload[] = { 0x00, 0x00, 0x00, 0x04, 0x00 };
            goodix_send_cmd_ssm (ssm, dev, 8, 1, payload, sizeof (payload));
        }
        break;

    case INIT_UPLOAD_CONFIG:
        {
            self->config_frames = goodix_encode_command (9, 0, milanf_config_blob, sizeof (milanf_config_blob));
            self->config_frame_idx = 0;
            guint8 *chunk = g_ptr_array_index (self->config_frames, 0);

            FpiUsbTransfer *transfer = fpi_usb_transfer_new (dev);
            transfer->ssm = ssm;
            fpi_usb_transfer_fill_bulk_full (transfer, EP_BULK_OUT, g_memdup2 (chunk, USB_FRAME_SIZE), USB_FRAME_SIZE, g_free);
            fpi_usb_transfer_submit (transfer, DEFAULT_TIMEOUT, fpi_device_get_cancellable (dev), goodix_config_chunk_cb, NULL);
        }
        break;

    default:
        g_assert_not_reached ();
    }
}

static void
goodix_init_complete (FpiSsm *ssm, FpDevice *dev, GError *error)
{
    FpImageDevice *img_dev = FP_IMAGE_DEVICE (dev);
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);
    g_message ("Goodix: init SSM complete, error=%s", error ? error->message : "none");
    if (!error)
        self->initialized = TRUE;
    fpi_image_device_activate_complete (img_dev, error);
}

static void
goodix_dev_activate (FpImageDevice *dev)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);
    g_message ("Goodix: goodix_dev_activate (initialized=%d)", self->initialized);
    if (self->initialized)
    {
        fpi_image_device_activate_complete (dev, NULL);
        return;
    }

    g_message ("Goodix: starting initial SSM");
    FpiSsm *ssm = fpi_ssm_new (FP_DEVICE (dev), goodix_init_ssm_state, INIT_NUM_STATES);
    fpi_ssm_start (ssm, goodix_init_complete);
}

static void
goodix_dev_deactivate (FpImageDevice *dev)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);
    self->dev_state = FPI_IMAGE_DEVICE_STATE_DEACTIVATING;
    self->waiting_settle = FALSE;
    g_clear_object (&self->pending_img);
    g_clear_pointer (&self->rearm_source, g_source_destroy);
    g_clear_pointer (&self->finger_off_source, g_source_destroy);
    g_message ("Goodix: goodix_dev_deactivate complete");
    fpi_image_device_deactivate_complete (dev, NULL);
}

static void
goodix_stream_read_cb (FpiUsbTransfer *transfer, FpDevice *dev, gpointer user_data, GError *error)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);
    guint8 *buf = transfer->buffer;
    gsize len = transfer->actual_length;

    if (error)
    {
        if (g_error_matches (error, G_IO_ERROR, G_IO_ERROR_CANCELLED))
        {
            g_clear_error (&error);
            return;
        }

        g_warning ("Goodix: stream_read_cb error: %s", error->message);
        fpi_image_device_session_error (FP_IMAGE_DEVICE (dev), error);
        return;
    }

    if (len >= 3 && (buf[0] >> 4) == 2 && !(buf[0] & 1))
    {
        /* First image frame packet */
        self->expected_bytes = buf[1] | (buf[2] << 8);
        g_byte_array_set_size (self->rx_buf, 0);
        g_byte_array_append (self->rx_buf, &buf[3], len - 3);
    }
    else if (buf[0] & 1 && self->expected_bytes > 0)
    {
        /* Continuation packet */
        g_byte_array_append (self->rx_buf, &buf[1], len - 1);
    }

    if (self->expected_bytes > 0 && self->rx_buf->len >= self->expected_bytes)
    {
        /* Complete frame received */
        guint8 *packed = &self->rx_buf->data[5]; /* Skip 5-byte device header */

        /* 1. LFSR stream descrambling */
        goodix_descramble (packed, WIRE_PACKED_PIXELS, 0x12345678);

        /* 2. Unpack 12-bit to 16-bit integers */
        guint16 *unpacked = g_malloc (TOTAL_PIXELS * sizeof (guint16));
        goodix_unpack_12bit (packed, unpacked);

        /* 3. 2D Baseline equalization, touch metrics, and FpImage creation */
        gdouble mean = 0.0, std_dev = 0.0, diff = 0.0;
        FpImage *img = goodix_process_frame (unpacked, &mean, &std_dev, &diff);
        g_free (unpacked);

        self->expected_bytes = 0;
        g_byte_array_set_size (self->rx_buf, 0);

        /* Touch condition: conductive finger drops capacitance mean below 2280 AND creates ridge variance >= 65 */
        gboolean finger_present = (mean < 2280.0 && std_dev >= 65.0);

        if (self->dev_state == FPI_IMAGE_DEVICE_STATE_AWAIT_FINGER_OFF)
        {
            if (finger_present)
            {
                /* User is still holding their finger on the sensor - wait until they lift it! */
                g_message ("Goodix: finger still on sensor (mean=%.1f, std=%.1f), waiting for finger lift...", mean, std_dev);
                g_object_unref (img);
                g_clear_pointer (&self->rearm_source, g_source_destroy);
                self->rearm_source = fpi_device_add_timeout (dev, 120, goodix_rearm_idle, NULL, NULL);
                return;
            }

            /* Finger is lifted! */
            g_message ("Goodix: finger lifted detected (mean=%.1f, std=%.1f), ready for next touch", mean, std_dev);
            g_clear_pointer (&self->rearm_source, g_source_destroy);
            g_clear_pointer (&self->finger_off_source, g_source_destroy);
            g_object_unref (img);
            fpi_image_device_report_finger_status (FP_IMAGE_DEVICE (dev), FALSE);
            return;
        }

        if (self->dev_state == FPI_IMAGE_DEVICE_STATE_AWAIT_FINGER_ON)
        {
            if (self->waiting_settle)
            {
                self->waiting_settle = FALSE;
                FpImage *fallback = g_steal_pointer (&self->pending_img);
                FpImage *chosen = NULL;
                gdouble c_mean = mean, c_std = std_dev, c_diff = diff;

                if (finger_present)
                {
                    chosen = img;
                    g_clear_object (&fallback);
                    g_message ("Goodix: settled finger frame captured! (mean=%.1f, std=%.1f, diff=%.1f; initial was mean=%.1f, std=%.1f)",
                               c_mean, c_std, c_diff, self->pending_mean, self->pending_std);
                }
                else if (fallback)
                {
                    chosen = fallback;
                    g_object_unref (img);
                    c_mean = self->pending_mean;
                    c_std = self->pending_std;
                    c_diff = self->pending_diff;
                    g_message ("Goodix: finger lifted during settle delay, using initial frame (mean=%.1f, std=%.1f, diff=%.1f)",
                               c_mean, c_std, c_diff);
                }
                else
                {
                    g_object_unref (img);
                    g_clear_pointer (&self->rearm_source, g_source_destroy);
                    self->rearm_source = fpi_device_add_timeout (dev, 120, goodix_rearm_idle, NULL, NULL);
                    return;
                }

                g_clear_pointer (&self->rearm_source, g_source_destroy);
                g_clear_pointer (&self->finger_off_source, g_source_destroy);
                fpi_image_device_report_finger_status (FP_IMAGE_DEVICE (dev), TRUE);

                /* Submit captured image to libfprint engine */
                fpi_image_device_image_captured (FP_IMAGE_DEVICE (dev), chosen);
                return;
            }

            if (!finger_present)
            {
                /* Empty sensor / no finger touch */
                g_object_unref (img);
                g_clear_pointer (&self->rearm_source, g_source_destroy);
                self->rearm_source = fpi_device_add_timeout (dev, 120, goodix_rearm_idle, NULL, NULL);
                return;
            }

            /* Wait briefly so the finger settles flat on the sensor before grabbing the final frame */
            g_message ("Goodix: initial finger touch detected (mean=%.1f, std=%.1f, diff=%.1f), waiting %dms to settle...",
                       mean, std_dev, diff, FINGER_SETTLE_DELAY_MS);
            g_clear_object (&self->pending_img);
            self->pending_img = img;
            self->pending_mean = mean;
            self->pending_std = std_dev;
            self->pending_diff = diff;
            self->waiting_settle = TRUE;
            g_clear_pointer (&self->rearm_source, g_source_destroy);
            self->rearm_source = fpi_device_add_timeout (dev, FINGER_SETTLE_DELAY_MS, goodix_rearm_idle, NULL, NULL);
            return;
        }

        g_object_unref (img);
        return;
    }

    /* While waiting for finger touch, use timeout 0 (infinite wait). During frame receive, use DEFAULT_TIMEOUT. */
    guint timeout = (self->expected_bytes > 0) ? DEFAULT_TIMEOUT : 0;
    FpiUsbTransfer *next_tf = fpi_usb_transfer_new (dev);
    fpi_usb_transfer_fill_bulk (next_tf, EP_BULK_IN, USB_FRAME_SIZE);
    fpi_usb_transfer_submit (next_tf, timeout, goodix_get_cancellable (dev), goodix_stream_read_cb, NULL);
}

static void
goodix_finger_off_timeout (FpDevice *dev, gpointer user_data G_GNUC_UNUSED)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);
    self->finger_off_source = NULL;
    if (self->dev_state != FPI_IMAGE_DEVICE_STATE_AWAIT_FINGER_OFF)
        return;
    g_message ("Goodix: fallback finger off timeout triggered, reporting finger lifted");
    fpi_image_device_report_finger_status (FP_IMAGE_DEVICE (dev), FALSE);
}

static void
goodix_dev_change_state (FpImageDevice *dev, FpiImageDeviceState state)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);
    self->dev_state = state;
    self->waiting_settle = FALSE;
    g_clear_object (&self->pending_img);
    g_clear_pointer (&self->rearm_source, g_source_destroy);
    g_clear_pointer (&self->finger_off_source, g_source_destroy);
    g_message ("Goodix: change_state to %d (AWAIT_FINGER_ON=%d, AWAIT_FINGER_OFF=%d)",
               state, FPI_IMAGE_DEVICE_STATE_AWAIT_FINGER_ON, FPI_IMAGE_DEVICE_STATE_AWAIT_FINGER_OFF);

    if (state == FPI_IMAGE_DEVICE_STATE_AWAIT_FINGER_ON)
    {
        self->expected_bytes = 0;
        g_byte_array_set_size (self->rx_buf, 0);

        /* Arm sensor for image capture */
        GPtrArray *frames = goodix_encode_command (2, 0, (const guint8 *)"\x01\x00", 2);
        guint8 *chunk = g_ptr_array_index (frames, 0);

        FpiUsbTransfer *arm_tf = fpi_usb_transfer_new (FP_DEVICE (dev));
        fpi_usb_transfer_fill_bulk_full (arm_tf, EP_BULK_OUT, g_memdup2 (chunk, USB_FRAME_SIZE), USB_FRAME_SIZE, g_free);
        fpi_usb_transfer_submit (arm_tf, DEFAULT_TIMEOUT, NULL, goodix_generic_write_cb, NULL);
        g_ptr_array_unref (frames);

        /* Start bulk read loop: timeout 0 (infinite wait until finger touches sensor) */
        FpiUsbTransfer *transfer = fpi_usb_transfer_new (FP_DEVICE (dev));
        fpi_usb_transfer_fill_bulk (transfer, EP_BULK_IN, USB_FRAME_SIZE);
        fpi_usb_transfer_submit (transfer, 0, goodix_get_cancellable (FP_DEVICE (dev)), goodix_stream_read_cb, NULL);
    }
    else if (state == FPI_IMAGE_DEVICE_STATE_AWAIT_FINGER_OFF)
    {
        g_message ("Goodix: AWAIT_FINGER_OFF: checking sensor to verify finger is lifted...");
        self->expected_bytes = 0;
        g_byte_array_set_size (self->rx_buf, 0);

        /* Arm sensor to monitor for finger lift */
        GPtrArray *frames = goodix_encode_command (2, 0, (const guint8 *)"\x01\x00", 2);
        guint8 *chunk = g_ptr_array_index (frames, 0);

        FpiUsbTransfer *arm_tf = fpi_usb_transfer_new (FP_DEVICE (dev));
        fpi_usb_transfer_fill_bulk_full (arm_tf, EP_BULK_OUT, g_memdup2 (chunk, USB_FRAME_SIZE), USB_FRAME_SIZE, g_free);
        fpi_usb_transfer_submit (arm_tf, DEFAULT_TIMEOUT, NULL, goodix_generic_write_cb, NULL);
        g_ptr_array_unref (frames);

        FpiUsbTransfer *transfer = fpi_usb_transfer_new (FP_DEVICE (dev));
        fpi_usb_transfer_fill_bulk (transfer, EP_BULK_IN, USB_FRAME_SIZE);
        fpi_usb_transfer_submit (transfer, 0, goodix_get_cancellable (FP_DEVICE (dev)), goodix_stream_read_cb, NULL);

        /* Fallback timeout (5000ms) in case skin residue delays drop below threshold */
        self->finger_off_source = fpi_device_add_timeout (FP_DEVICE (dev), 5000, goodix_finger_off_timeout, NULL, NULL);
    }
}

static void
goodix_dev_init (FpImageDevice *dev)
{
    GError *error = NULL;
    GUsbDevice *usb_dev = fpi_device_get_usb_device (FP_DEVICE (dev));
    gboolean claimed = g_usb_device_claim_interface (usb_dev, 1, G_USB_DEVICE_CLAIM_INTERFACE_BIND_KERNEL_DRIVER, &error);
    g_message ("Goodix: goodix_dev_init claim interface: %s (error=%s)", claimed ? "OK" : "FAILED", error ? error->message : "none");
    if (!claimed)
    {
        fpi_image_device_open_complete (dev, error);
        return;
    }
    fpi_image_device_open_complete (dev, NULL);
}

static void
goodix_dev_deinit (FpImageDevice *dev)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (dev);
    self->initialized = FALSE;
    GError *error = NULL;
    GUsbDevice *usb_dev = fpi_device_get_usb_device (FP_DEVICE (dev));
    g_usb_device_release_interface (usb_dev, 1, G_USB_DEVICE_CLAIM_INTERFACE_BIND_KERNEL_DRIVER, &error);
    fpi_image_device_close_complete (dev, error);
}

static const FpIdEntry id_table[] = {
    { .vid = GOODIX_VID, .pid = GOODIX_PID, },
    { .vid = 0, .pid = 0, .driver_data = 0 },
};

static void
fpi_device_goodixmilan_init (FpiDeviceGoodixMilan *self)
{
    self->rx_buf = g_byte_array_new ();
}

static void
fpi_device_goodixmilan_finalize (GObject *object)
{
    FpiDeviceGoodixMilan *self = FPI_DEVICE_GOODIXMILAN (object);
    g_clear_object (&self->pending_img);
    g_clear_pointer (&self->rearm_source, g_source_destroy);
    g_clear_pointer (&self->finger_off_source, g_source_destroy);
    g_byte_array_unref (self->rx_buf);
    if (self->config_frames)
        g_ptr_array_unref (self->config_frames);
    G_OBJECT_CLASS (fpi_device_goodixmilan_parent_class)->finalize (object);
}

static void
fpi_device_goodixmilan_class_init (FpiDeviceGoodixMilanClass *klass)
{
    FpDeviceClass *dev_class = FP_DEVICE_CLASS (klass);
    FpImageDeviceClass *img_class = FP_IMAGE_DEVICE_CLASS (klass);
    GObjectClass *obj_class = G_OBJECT_CLASS (klass);

    obj_class->finalize = fpi_device_goodixmilan_finalize;

    dev_class->id = FP_COMPONENT;
    dev_class->full_name = "Goodix Milan GF5288 Fingerprint Sensor";
    dev_class->type = FP_DEVICE_TYPE_USB;
    dev_class->id_table = id_table;
    dev_class->scan_type = FP_SCAN_TYPE_PRESS;
    dev_class->temp_hot_seconds = -1;

    img_class->img_height = FRAME_HEIGHT * 2;
    img_class->img_width = FRAME_WIDTH * 2;
    img_class->bz3_threshold = 16;

    img_class->img_open = goodix_dev_init;
    img_class->img_close = goodix_dev_deinit;
    img_class->activate = goodix_dev_activate;
    img_class->deactivate = goodix_dev_deactivate;
    img_class->change_state = goodix_dev_change_state;
}
