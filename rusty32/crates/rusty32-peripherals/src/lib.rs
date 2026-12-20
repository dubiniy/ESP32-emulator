use std::collections::VecDeque;
use std::fmt;

// ==================================================
// PERIPHERAL ERRORS
// ==================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeripheralError {
    InvalidPin(u8),
    InvalidUart(u8),
    InvalidTimer(u8),
    PinNotConfigured(u8),
}

impl fmt::Display for PeripheralError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPin(pin) => write!(f, "Invalid GPIO pin: {pin}"),
            Self::InvalidUart(id) => write!(f, "Invalid UART id: {id}"),
            Self::InvalidTimer(id) => write!(f, "Invalid timer id: {id}"),
            Self::PinNotConfigured(pin) => {
                write!(f, "GPIO pin {pin} is not configured as output")
            }
        }
    }
}

impl std::error::Error for PeripheralError {}

// ==================================================
// GPIO
// ==================================================

pub const GPIO_PIN_COUNT: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpioMode {
    Input,
    Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpioPin {
    pub mode: GpioMode,
    pub level: bool,
}

impl Default for GpioPin {
    fn default() -> Self {
        Self {
            mode: GpioMode::Input,
            level: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Gpio {
    pins: [GpioPin; GPIO_PIN_COUNT],
}

impl Gpio {
    pub fn new() -> Self {
        Self {
            pins: [GpioPin::default(); GPIO_PIN_COUNT],
        }
    }

    fn get_pin(&self, pin: u8) -> Result<&GpioPin, PeripheralError> {
        self.pins
            .get(pin as usize)
            .ok_or(PeripheralError::InvalidPin(pin))
    }

    fn get_pin_mut(&mut self, pin: u8) -> Result<&mut GpioPin, PeripheralError> {
        self.pins
            .get_mut(pin as usize)
            .ok_or(PeripheralError::InvalidPin(pin))
    }

    pub fn configure(&mut self, pin: u8, mode: GpioMode) -> Result<(), PeripheralError> {
        let gpio = self.get_pin_mut(pin)?;
        gpio.mode = mode;

        Ok(())
    }

    pub fn write(&mut self, pin: u8, level: bool) -> Result<(), PeripheralError> {
        let gpio = self.get_pin_mut(pin)?;

        if gpio.mode != GpioMode::Output {
            return Err(PeripheralError::PinNotConfigured(pin));
        }

        gpio.level = level;
        Ok(())
    }

    pub fn read(&self, pin: u8) -> Result<bool, PeripheralError> {
        Ok(self.get_pin(pin)?.level)
    }

    pub fn mode(&self, pin: u8) -> Result<GpioMode, PeripheralError> {
        Ok(self.get_pin(pin)?.mode)
    }

    pub fn pin_count(&self) -> usize {
        self.pins.len()
    }
}

impl Default for Gpio {
    fn default() -> Self {
        Self::new()
    }
}

// ==================================================
// UART
// ==================================================

#[derive(Debug, Clone)]
pub struct Uart {
    pub baud_rate: u32,
    enabled: bool,
    tx_buffer: VecDeque<u8>,
    rx_buffer: VecDeque<u8>,
}

impl Uart {
    pub fn new(baud_rate: u32) -> Self {
        Self {
            baud_rate,
            enabled: false,
            tx_buffer: VecDeque::new(),
            rx_buffer: VecDeque::new(),
        }
    }

    pub fn enable(&mut self) {
        self.enabled = true;
    }

    pub fn disable(&mut self) {
        self.enabled = false;
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn write_byte(&mut self, value: u8) -> Result<(), PeripheralError> {
        if !self.enabled {
            return Err(PeripheralError::InvalidUart(0));
        }

        self.tx_buffer.push_back(value);
        Ok(())
    }

    pub fn read_byte(&mut self) -> Option<u8> {
        if !self.enabled {
            return None;
        }

        self.rx_buffer.pop_front()
    }

    pub fn inject_rx(&mut self, value: u8) {
        self.rx_buffer.push_back(value);
    }

    pub fn take_tx(&mut self) -> Option<u8> {
        self.tx_buffer.pop_front()
    }

    pub fn tx_pending(&self) -> usize {
        self.tx_buffer.len()
    }

    pub fn rx_pending(&self) -> usize {
        self.rx_buffer.len()
    }

    pub fn clear(&mut self) {
        self.tx_buffer.clear();
        self.rx_buffer.clear();
    }
}

impl Default for Uart {
    fn default() -> Self {
        Self::new(115_200)
    }
}

// ==================================================
// TIMER
// ==================================================

#[derive(Debug, Clone)]
pub struct Timer {
    counter: u64,
    compare: Option<u64>,
    enabled: bool,
    interrupt_pending: bool,
}

impl Timer {
    pub fn new() -> Self {
        Self {
            counter: 0,
            compare: None,
            enabled: false,
            interrupt_pending: false,
        }
    }

    pub fn start(&mut self) {
        self.enabled = true;
    }

    pub fn stop(&mut self) {
        self.enabled = false;
    }

    pub fn reset(&mut self) {
        self.counter = 0;
        self.interrupt_pending = false;
    }

    pub fn set_compare(&mut self, value: Option<u64>) {
        self.compare = value;
        self.interrupt_pending = false;
    }

    pub fn tick(&mut self, cycles: u64) {
        if !self.enabled {
            return;
        }

        self.counter = self.counter.saturating_add(cycles);

        if let Some(compare) = self.compare {
            if self.counter >= compare {
                self.interrupt_pending = true;
            }
        }
    }

    pub fn counter(&self) -> u64 {
        self.counter
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn interrupt_pending(&self) -> bool {
        self.interrupt_pending
    }

    pub fn clear_interrupt(&mut self) {
        self.interrupt_pending = false;
    }
}

impl Default for Timer {
    fn default() -> Self {
        Self::new()
    }
}

// ==================================================
// PERIPHERAL BUS
// ==================================================

#[derive(Debug, Clone)]
pub struct PeripheralBus {
    pub gpio: Gpio,
    pub uart0: Uart,
    pub uart1: Uart,
    pub timer0: Timer,
    pub timer1: Timer,
}

impl PeripheralBus {
    pub fn new() -> Self {
        Self {
            gpio: Gpio::new(),
            uart0: Uart::default(),
            uart1: Uart::default(),
            timer0: Timer::new(),
            timer1: Timer::new(),
        }
    }

    pub fn tick(&mut self, cycles: u64) {
        self.timer0.tick(cycles);
        self.timer1.tick(cycles);
    }

    pub fn reset(&mut self) {
        self.gpio = Gpio::new();

        self.uart0 = Uart::default();
        self.uart1 = Uart::default();

        self.timer0 = Timer::new();
        self.timer1 = Timer::new();
    }
}

impl Default for PeripheralBus {
    fn default() -> Self {
        Self::new()
    }
}

// ==================================================
// TESTS
// ==================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpio_output_write_and_read() {
        let mut gpio = Gpio::new();

        gpio.configure(2, GpioMode::Output).unwrap();
        gpio.write(2, true).unwrap();

        assert!(gpio.read(2).unwrap());
    }

    #[test]
    fn gpio_input_rejects_write() {
        let mut gpio = Gpio::new();

        assert_eq!(
            gpio.write(3, true),
            Err(PeripheralError::PinNotConfigured(3))
        );
    }

    #[test]
    fn gpio_rejects_invalid_pin() {
        let mut gpio = Gpio::new();

        assert_eq!(
            gpio.configure(40, GpioMode::Output),
            Err(PeripheralError::InvalidPin(40))
        );
    }

    #[test]
    fn gpio_has_40_pins() {
        let gpio = Gpio::new();
        assert_eq!(gpio.pin_count(), 40);
    }

    #[test]
    fn uart_transmits_bytes() {
        let mut uart = Uart::default();
        uart.enable();

        uart.write_byte(b'A').unwrap();
        uart.write_byte(b'B').unwrap();

        assert_eq!(uart.take_tx(), Some(b'A'));
        assert_eq!(uart.take_tx(), Some(b'B'));
        assert_eq!(uart.take_tx(), None);
    }

    #[test]
    fn uart_receives_bytes() {
        let mut uart = Uart::default();
        uart.enable();

        uart.inject_rx(b'X');

        assert_eq!(uart.read_byte(), Some(b'X'));
        assert_eq!(uart.read_byte(), None);
    }

    #[test]
    fn uart_does_not_transmit_when_disabled() {
        let mut uart = Uart::default();

        assert!(uart.write_byte(b'A').is_err());
    }

    #[test]
    fn timer_counts_cycles() {
        let mut timer = Timer::new();

        timer.start();
        timer.tick(10);

        assert_eq!(timer.counter(), 10);
    }

    #[test]
    fn stopped_timer_does_not_count() {
        let mut timer = Timer::new();

        timer.tick(10);

        assert_eq!(timer.counter(), 0);
    }

    #[test]
    fn timer_sets_compare_interrupt() {
        let mut timer = Timer::new();

        timer.set_compare(Some(100));
        timer.start();

        timer.tick(60);
        assert!(!timer.interrupt_pending());

        timer.tick(40);
        assert!(timer.interrupt_pending());
    }

    #[test]
    fn timer_interrupt_can_be_cleared() {
        let mut timer = Timer::new();

        timer.set_compare(Some(5));
        timer.start();
        timer.tick(5);

        assert!(timer.interrupt_pending());

        timer.clear_interrupt();

        assert!(!timer.interrupt_pending());
    }

    #[test]
    fn peripheral_bus_ticks_timers() {
        let mut peripherals = PeripheralBus::new();

        peripherals.timer0.start();
        peripherals.timer1.start();

        peripherals.tick(25);

        assert_eq!(peripherals.timer0.counter(), 25);
        assert_eq!(peripherals.timer1.counter(), 25);
    }

    #[test]
    fn peripheral_bus_reset_clears_state() {
        let mut peripherals = PeripheralBus::new();

        peripherals.timer0.start();
        peripherals.timer0.tick(100);

        peripherals.uart0.enable();
        peripherals.uart0.write_byte(b'A').unwrap();

        peripherals.reset();

        assert_eq!(peripherals.timer0.counter(), 0);
        assert_eq!(peripherals.uart0.tx_pending(), 0);
        assert!(!peripherals.uart0.is_enabled());
    }
}
