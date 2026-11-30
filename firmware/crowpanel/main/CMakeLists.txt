idf_component_register(SRCS "main.cpp" "dial.cpp" INCLUDE_DIRS "." REQUIRES crowpanel-lgfx esp_driver_usb_serial_jtag esp_driver_gpio esp_driver_i2c esp_driver_rmt esp_timer json nvs_flash)
