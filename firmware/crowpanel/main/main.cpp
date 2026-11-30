#include "Panel_CrowPanel.hpp"
#include "cJSON.h"
#include "dial.hpp"
#include "encoder.hpp"
#include "driver/gpio.h"
#include "driver/i2c_master.h"
#include "driver/rmt_tx.h"
#include "driver/usb_serial_jtag.h"
#include "esp_crc.h"
#include "esp_heap_caps.h"
#include "esp_timer.h"
#include "nvs.h"
#include "nvs_flash.h"
#include <algorithm>

namespace {
constexpr gpio_num_t enc_a = GPIO_NUM_45, enc_b = GPIO_NUM_42, button = GPIO_NUM_41, backlight = GPIO_NUM_46;
constexpr int frame_bytes = 360 * 360 * 2;
int64_t now() {
    return esp_timer_get_time() / 1000;
}
class Display : public lgfx::LGFX_Device {
    lgfx::Bus_SPI bus;
    lgfx::Panel_CrowPanel panel;

  public:
    Display() {
        auto b = bus.config();
        b.spi_host = SPI2_HOST;
        b.freq_write = 80000000;
        b.freq_read = 20000000;
        b.pin_sclk = 10;
        b.pin_mosi = 11;
        b.pin_miso = -1;
        b.pin_dc = 3;
        b.spi_3wire = true;
        b.dma_channel = SPI_DMA_CH_AUTO;
        bus.config(b);
        panel.setBus(&bus);
        auto p = panel.config();
        p.pin_cs = 9;
        p.pin_rst = 14;
        p.panel_width = p.memory_width = 360;
        p.panel_height = p.memory_height = 360;
        p.rgb_order = true;
        p.invert = false;
        p.readable = false;
        panel.config(p);
        setPanel(&panel);
    }
};
Display display;
lgfx::LGFX_Sprite frame(&display);
Dial dial(frame);
nvs_handle_t prefs;
bool prefs_ok = false;
i2c_master_dev_handle_t touch_dev;
int chip_id = -1, last_x = 180, last_y = 180;
bool touching = false, button_blocked = false, raw_btn = false, stable_btn = false;
int64_t button_change = 0, button_down = 0, last_touch = 0, last_activity = 0, last_host = 0;
QueueHandle_t turns;
RotaryEncoder encoder;
unsigned frames = 0, touch_events = 0, steps = 0;
uint32_t crc = 0;
rmt_channel_handle_t leds;
rmt_encoder_handle_t led_encoder;
void output(gpio_num_t pin, int value) {
    gpio_reset_pin(pin);
    gpio_set_direction(pin, GPIO_MODE_OUTPUT);
    gpio_set_level(pin, value);
}
void input(gpio_num_t pin) {
    gpio_reset_pin(pin);
    gpio_set_direction(pin, GPIO_MODE_INPUT);
    gpio_pullup_en(pin);
}
unsigned encoder_phases() {
    return (gpio_get_level(enc_a) << 1) | gpio_get_level(enc_b);
}
void encoder_isr(void *) {
    const int delta = encoder.update(encoder_phases());
    if (delta)
        xQueueSendFromISR(turns, &delta, nullptr);
}
void led_init() {
    rmt_tx_channel_config_t tx = {};
    tx.gpio_num = GPIO_NUM_48;
    tx.clk_src = RMT_CLK_SRC_DEFAULT;
    tx.resolution_hz = 10000000;
    tx.mem_block_symbols = 64;
    tx.trans_queue_depth = 1;
    ESP_ERROR_CHECK(rmt_new_tx_channel(&tx, &leds));
    rmt_bytes_encoder_config_t e = {};
    e.bit0.level0 = 1;
    e.bit0.duration0 = 3;
    e.bit0.duration1 = 9;
    e.bit1.level0 = 1;
    e.bit1.duration0 = 8;
    e.bit1.duration1 = 4;
    e.flags.msb_first = 1;
    ESP_ERROR_CHECK(rmt_new_bytes_encoder(&e, &led_encoder));
    ESP_ERROR_CHECK(rmt_enable(leds));
}
void attention(bool on) {
    static int previous = -1;
    if (previous == on)
        return;
    previous = on;
    static uint8_t bytes[24];
    for (int i = 0; i < 8; i++) {
        bytes[i * 3] = on ? 9 : 0;
        bytes[i * 3 + 1] = on ? 26 : 0;
        bytes[i * 3 + 2] = 0;
    }
    rmt_transmit_config_t cfg = {};
    rmt_transmit(leds, led_encoder, bytes, sizeof(bytes), &cfg);
    rmt_tx_wait_all_done(leds, 20);
}
void init_touch() {
    output(GPIO_NUM_13, 0);
    vTaskDelay(pdMS_TO_TICKS(12));
    gpio_set_level(GPIO_NUM_13, 1);
    vTaskDelay(pdMS_TO_TICKS(100));
    input(GPIO_NUM_5);
    i2c_master_bus_config_t bus = {};
    bus.i2c_port = I2C_NUM_0;
    bus.sda_io_num = GPIO_NUM_6;
    bus.scl_io_num = GPIO_NUM_7;
    bus.clk_source = I2C_CLK_SRC_DEFAULT;
    bus.glitch_ignore_cnt = 7;
    bus.flags.enable_internal_pullup = true;
    i2c_master_bus_handle_t handle;
    ESP_ERROR_CHECK(i2c_new_master_bus(&bus, &handle));
    i2c_device_config_t dev = {};
    dev.device_address = 0x15;
    dev.scl_speed_hz = 400000;
    ESP_ERROR_CHECK(i2c_master_bus_add_device(handle, &dev, &touch_dev));
    uint8_t reg = 0xa7, id;
    if (i2c_master_transmit_receive(touch_dev, &reg, 1, &id, 1, 30) == ESP_OK)
        chip_id = id;
    const uint8_t setup[][2] = {{0xfa, 0x40}, {0xec, 0}, {0xfe, 0xff}};
    for (auto &cmd : setup)
        i2c_master_transmit(touch_dev, cmd, 2, 30);
}
void inputs() {
    int64_t t = now();
    int d;
    while (xQueueReceive(turns, &d, 0)) {
        ++steps;
        last_activity = t;
        if (!touching)
            dial.turn(d);
    }
    bool pressed = !gpio_get_level(button);
    if (pressed != raw_btn) {
        raw_btn = pressed;
        button_change = t;
    }
    if (t - button_change >= 25 && pressed != stable_btn) {
        stable_btn = pressed;
        last_activity = t;
        if (pressed) {
            button_down = t;
            button_blocked = button_blocked || touching;
        } else {
            if (!button_blocked)
                dial.press(button_down);
            button_blocked = false;
        }
    }
    if (stable_btn && !button_blocked && t - button_down >= 650) {
        dial.hold();
        button_blocked = true;
    }
    if (t - last_touch < 12)
        return;
    last_touch = t;
    uint8_t reg = 2, data[5];
    if (i2c_master_transmit_receive(touch_dev, &reg, 1, data, 5, 8) != ESP_OK)
        return;
    bool down = (data[0] & 15) == 1;
    if (down) {
        int x = ((data[1] & 15) << 8) | data[2], y = ((data[3] & 15) << 8) | data[4];
        if (x > 359 || y > 359 || (!x && !y))
            return;
        last_x = x;
        last_y = y;
        if (!touching)
            ++touch_events;
        if (pressed)
            button_blocked = true;
    }
    if (down || touching) {
        last_activity = t;
        dial.touch(down, last_x, last_y, t);
    }
    touching = down;
}
std::string str(cJSON *o, const char *k) {
    auto v = cJSON_GetObjectItemCaseSensitive(o, k);
    return cJSON_IsString(v) ? v->valuestring : "";
}
int num(cJSON *o, const char *k, int fallback) {
    auto v = cJSON_GetObjectItemCaseSensitive(o, k);
    return cJSON_IsNumber(v) ? v->valueint : fallback;
}
void status() {
    char b[340];
    const std::string &id = dial.current().id;
    const bool opaque = id.size() == 24 && id.find_first_not_of("0123456789abcdef") == std::string::npos;
    const char *selection = opaque ? id.c_str() : id == "desktop:empty" ? "empty" : "";
    snprintf(b, sizeof(b),
             "{\"dial\":1,\"page\":\"%s\",\"linked\":%s,\"demo\":%s,\"frames\":%u,\"crc\":%lu,\"touch_id\":%"
             "d,\"steps\":%u,\"touches\":%u,\"psram\":%u,\"selection\":\"%s\"}",
             dial.page_name(), dial.linked ? "true" : "false", dial.current().demo ? "true" : "false", frames,
             (unsigned long)crc, chip_id, steps, touch_events,
             unsigned(heap_caps_get_total_size(MALLOC_CAP_SPIRAM)), selection);
    dial_emit(b);
}
void command(const std::string &line) {
    if (line == "status") {
        status();
        return;
    }
    if (line == "ping") {
        last_host = now();
        return;
    }
    if (line == "capture565") {
        dial_emit("RGB565BE 360 360");
        const auto bytes = static_cast<const char *>(frame.getBuffer());
        for (int pos = 0; pos < frame_bytes;) {
            int n = usb_serial_jtag_write_bytes(bytes + pos, std::min(frame_bytes - pos, 1024),
                                                pdMS_TO_TICKS(250));
            if (n <= 0)
                break;
            pos += n;
        }
        return;
    }
    cJSON *o = cJSON_Parse(line.c_str());
    if (!o)
        return;
    auto rows = cJSON_GetObjectItemCaseSensitive(o, "sessions");
    if (cJSON_IsArray(rows) && cJSON_GetArraySize(rows) <= 24) {
        std::vector<Session> sessions;
        cJSON *row;
        cJSON_ArrayForEach(row, rows) {
            Session s;
            s.id = str(row, "id");
            s.provider = str(row, "provider");
            s.title = str(row, "title");
            if (s.id.empty() || s.id.size() > 160 || (s.provider != "Claude" && s.provider != "Codex") ||
                s.id.rfind("demo:", 0) == 0)
                continue;
            s.state = str(row, "state");
            s.model = str(row, "model");
            s.effort = str(row, "effort");
            s.task = str(row, "task");
            s.used = num(row, "used", -1);
            s.capacity = num(row, "capacity", 0);
            s.can_open = cJSON_IsTrue(cJSON_GetObjectItem(row, "open"));
            cJSON *m, *v;
            cJSON_ArrayForEach(m, cJSON_GetObjectItem(row, "models")) {
                Model model;
                model.name = str(m, "name");
                cJSON_ArrayForEach(v, cJSON_GetObjectItem(m, "efforts")) if (cJSON_IsString(v))
                    model.efforts.emplace_back(v->valuestring);
                if (!model.name.empty())
                    s.catalog.push_back(std::move(model));
            }
            sessions.push_back(std::move(s));
        }
        last_host = now();
        const auto previous = dial.pin;
        dial.snapshot(std::move(sessions), cJSON_IsTrue(cJSON_GetObjectItem(o, "followDesktop")));
        if (dial.pin != previous) {
            last_activity = now();
            if (raw_btn || stable_btn || !gpio_get_level(button))
                button_blocked = true;
        }
        dial_emit("{\"sync\":true}");
    } else if (cJSON_IsNumber(cJSON_GetObjectItem(o, "reply")))
        dial.response(num(o, "reply", -1), str(o, "message"));
    cJSON_Delete(o);
}
void serial_poll() {
    static std::string line;
    static bool overflow = false;
    char buf[1024];
    int n = usb_serial_jtag_read_bytes(buf, sizeof(buf), 0);
    for (int i = 0; i < n; i++) {
        if (buf[i] == '\n') {
            if (!overflow && !line.empty())
                command(line);
            line.clear();
            overflow = false;
        } else if (buf[i] != '\r') {
            if (line.size() < 48000)
                line += buf[i];
            else
                overflow = true;
        }
    }
}
} // namespace
void dial_emit(const std::string &line) {
    std::string record = line + "\n";
    usb_serial_jtag_write_bytes(record.data(), record.size(), pdMS_TO_TICKS(25));
}
void dial_save_pin(const std::string &id) {
    if (prefs_ok && nvs_set_str(prefs, "pin", id.c_str()) == ESP_OK)
        nvs_commit(prefs);
}
extern "C" void app_main() {
    output(GPIO_NUM_1, 1);
    output(GPIO_NUM_2, 1);
    output(GPIO_NUM_17, 1);
    output(GPIO_NUM_40, 0);
    output(backlight, 0);
    display.init();
    display.setRotation(0);
    display.setColorDepth(16);
    frame.setPsram(true);
    frame.setColorDepth(16);
    if (!frame.createSprite(360, 360))
        abort();
    init_touch();
    led_init();
    attention(false);
    input(enc_a);
    input(enc_b);
    input(button);
    turns = xQueueCreate(32, sizeof(int));
    ESP_ERROR_CHECK(gpio_install_isr_service(0));
    encoder.reset(encoder_phases());
    ESP_ERROR_CHECK(gpio_set_intr_type(enc_a, GPIO_INTR_ANYEDGE));
    ESP_ERROR_CHECK(gpio_set_intr_type(enc_b, GPIO_INTR_ANYEDGE));
    ESP_ERROR_CHECK(gpio_isr_handler_add(enc_a, encoder_isr, nullptr));
    ESP_ERROR_CHECK(gpio_isr_handler_add(enc_b, encoder_isr, nullptr));
    prefs_ok = nvs_flash_init() == ESP_OK && nvs_open("crowpanel", NVS_READWRITE, &prefs) == ESP_OK;
    char saved[170];
    size_t len = sizeof(saved);
    if (prefs_ok && nvs_get_str(prefs, "pin", saved, &len) == ESP_OK)
        dial.restore_pin(saved);
    usb_serial_jtag_driver_config_t usb = {};
    usb.rx_buffer_size = 8192;
    usb.tx_buffer_size = 4096;
    ESP_ERROR_CHECK(usb_serial_jtag_driver_install(&usb));
    last_activity = now();
    for (;;) {
        inputs();
        serial_poll();
        dial.expire(now());
        if (dial.linked && now() - last_host > 10000)
            dial.offline();
        if (!dial.sleeping && now() - last_activity > 300000 && dial.current().state != "Needs you") {
            dial.sleeping = true;
            dial.dirty = true;
        }
        if (dial.dirty) {
            dial.draw();
            frame.pushSprite(0, 0);
            gpio_set_level(backlight, !dial.sleeping);
            crc = esp_crc32_le(0, static_cast<const uint8_t *>(frame.getBuffer()), frame_bytes);
            ++frames;
            attention(dial.linked && dial.current().state == "Needs you");
        }
        vTaskDelay(pdMS_TO_TICKS(2));
    }
}
