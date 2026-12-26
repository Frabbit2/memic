cmake_minimum_required(VERSION 3.13)

set(PICO_BOARD waveshare_rp2040_zero CACHE STRING "Target board (exact 2MB flash clone of Pico mini)")

# Pull in Raspberry Pi Pico SDK (set PICO_SDK_PATH in environment / CI)
include($ENV{PICO_SDK_PATH}/external/pico_sdk_import.cmake)

project(memic C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

pico_sdk_init()

add_executable(memic
    src/main.c
    src/usb_descriptors.c
)

pico_generate_pio_header(memic ${CMAKE_CURRENT_LIST_DIR}/src/i2s_in.pio)

target_include_directories(memic PRIVATE
    ${CMAKE_CURRENT_LIST_DIR}/src
)

target_link_libraries(memic PRIVATE
    pico_stdlib
    hardware_pio
    hardware_dma
    hardware_clocks
    tinyusb_device
    tinyusb_board
)

# Pure USB microphone: disable stdio over USB/UART
pico_enable_stdio_usb(memic 0)
pico_enable_stdio_uart(memic 0)

# Generate .uf2 / .bin / .hex outputs
pico_add_extra_outputs(memic)
