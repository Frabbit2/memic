cmake_minimum_required(VERSION 3.13)

set(PICO_BOARD waveshare_rp2040_zero CACHE STRING "Target board (exact 2MB flash clone of Pico mini)")

# Pull in Raspberry Pi Pico SDK (set PICO_SDK_PATH in environment / CI)
include($ENV{PICO_SDK_PATH}/external/pico_sdk_import.cmake)

project(rp2040_inmp441_mic C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

pico_sdk_init()

add_executable(rp2040_inmp441_mic
    src/main.c
    src/usb_descriptors.c
)

pico_generate_pio_header(rp2040_inmp441_mic ${CMAKE_CURRENT_LIST_DIR}/src/i2s_in.pio)

target_include_directories(rp2040_inmp441_mic PRIVATE
    ${CMAKE_CURRENT_LIST_DIR}/src
)

target_link_libraries(rp2040_inmp441_mic PRIVATE
    pico_stdlib
    hardware_pio
    hardware_dma
    hardware_clocks
    tinyusb_device
    tinyusb_board
)

# Pure USB microphone: disable stdio over USB/UART
pico_enable_stdio_usb(rp2040_inmp441_mic 0)
pico_enable_stdio_uart(rp2040_inmp441_mic 0)

# Generate .uf2 / .bin / .hex outputs
pico_add_extra_outputs(rp2040_inmp441_mic)
