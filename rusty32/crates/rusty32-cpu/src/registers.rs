use std::fmt;

pub const PHYSICAL_REGISTER_COUNT: usize = 64;
pub const VISIBLE_REGISTER_COUNT: usize = 16;

// --------------------------------------------------
// REGISTER ERRORS
// --------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterError {
    InvalidRegister(usize),
    InvalidWindowBase(u8),
}

impl fmt::Display for RegisterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRegister(index) => {
                write!(f, "Invalid register index: {}", index)
            }
            Self::InvalidWindowBase(base) => {
                write!(f, "Invalid window base: {}", base)
            }
        }
    }
}

impl std::error::Error for RegisterError {}

// --------------------------------------------------
// REGISTER FILE
// --------------------------------------------------

#[derive(Debug, Clone)]
pub struct RegisterFile {
    physical: [u32; PHYSICAL_REGISTER_COUNT],
    window_base: u8,
    window_start: u16,
}

impl RegisterFile {
    pub fn new() -> Self {
        Self {
            physical: [0; PHYSICAL_REGISTER_COUNT],
            window_base: 0,
            window_start: 0,
        }
    }

    // Convert visible register index to physical index.
    fn physical_index(&self, index: usize) -> Result<usize, RegisterError> {
        if index >= VISIBLE_REGISTER_COUNT {
            return Err(RegisterError::InvalidRegister(index));
        }

        let base = self.window_base as usize * 4;

        Ok((base + index) % PHYSICAL_REGISTER_COUNT)
    }

    pub fn read(&self, index: usize) -> Result<u32, RegisterError> {
        let physical_index = self.physical_index(index)?;

        Ok(self.physical[physical_index])
    }

    pub fn write(&mut self, index: usize, value: u32) -> Result<(), RegisterError> {
        let physical_index = self.physical_index(index)?;

        self.physical[physical_index] = value;

        Ok(())
    }

    pub fn set_window_base(&mut self, base: u8) -> Result<(), RegisterError> {
        if base >= 16 {
            return Err(RegisterError::InvalidWindowBase(base));
        }

        self.window_base = base;
        Ok(())
    }

    pub fn rotate_window(&mut self, increment: u8) -> Result<(), RegisterError> {
        if increment > 3 {
            return Err(RegisterError::InvalidWindowBase(increment));
        }

        self.window_base = (self.window_base + increment) % 16;
        Ok(())
    }

    pub fn window_base(&self) -> u8 {
        self.window_base
    }
    pub fn window_start(&self) -> u16 {
        self.window_start
    }

    pub fn set_window_start(&mut self, value: u16) {
        self.window_start = value;
    }

    pub fn mark_current_window(&mut self) {
        let bit = 1u16 << self.window_base;
        self.window_start |= bit;
    }

    pub fn clear_current_window(&mut self) {
        let bit = 1u16 << self.window_base;
        self.window_start &= !bit;
    }

    pub fn is_window_active(&self, base: u8) -> bool {
        if base >= 16 {
            return false;
        }

        (self.window_start & (1u16 << base)) != 0
    }

    pub fn read_physical(&self, index: usize) -> Result<u32, RegisterError> {
        self.physical
            .get(index)
            .copied()
            .ok_or(RegisterError::InvalidRegister(index))
    }

    pub fn write_physical(&mut self, index: usize, value: u32) -> Result<(), RegisterError> {
        let register = self
            .physical
            .get_mut(index)
            .ok_or(RegisterError::InvalidRegister(index))?;

        *register = value;
        Ok(())
    }

    pub fn reset(&mut self) {
        self.physical = [0; PHYSICAL_REGISTER_COUNT];
        self.window_base = 0;
        self.window_start = 0;
    }
}

impl Default for RegisterFile {
    fn default() -> Self {
        Self::new()
    }
}

// --------------------------------------------------
// TESTS
// --------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_register_write_read() {
        let mut registers = RegisterFile::new();

        registers.write(1, 123).unwrap();

        assert_eq!(registers.read(1).unwrap(), 123);
    }

    #[test]
    fn test_register_window() {
        let mut registers = RegisterFile::new();

        registers.write(0, 100).unwrap();

        registers.set_window_base(1).unwrap();

        assert_eq!(registers.read(0).unwrap(), 0);

        registers.write(0, 200).unwrap();

        assert_eq!(registers.read(0).unwrap(), 200);

        registers.set_window_base(0).unwrap();

        assert_eq!(registers.read(0).unwrap(), 100);
    }

    #[test]
    fn test_invalid_register() {
        let registers = RegisterFile::new();

        assert_eq!(registers.read(16), Err(RegisterError::InvalidRegister(16)));
    }

    #[test]
    fn test_invalid_window() {
        let mut registers = RegisterFile::new();

        assert_eq!(
            registers.set_window_base(16),
            Err(RegisterError::InvalidWindowBase(16))
        );
    }

    #[test]
    fn test_physical_register_access() {
        let mut registers = RegisterFile::new();

        registers.write_physical(32, 999).unwrap();

        assert_eq!(registers.read_physical(32).unwrap(), 999);
    }

    #[test]
    fn test_reset() {
        let mut registers = RegisterFile::new();

        registers.write(2, 555).unwrap();
        registers.set_window_base(1).unwrap();
        registers.set_window_start(0b00000101);

        registers.reset();

        assert_eq!(registers.window_base(), 0);
        assert_eq!(registers.window_start(), 0);
        assert_eq!(registers.read(2).unwrap(), 0);
    }
    #[test]
    fn test_window_start() {
        let mut registers = RegisterFile::new();

        assert_eq!(registers.window_start(), 0);

        registers.mark_current_window();

        assert_eq!(registers.window_start(), 1);
        assert!(registers.is_window_active(0));
        assert!(!registers.is_window_active(1));
    }

    #[test]
    fn test_window_start_multiple_windows() {
        let mut registers = RegisterFile::new();

        registers.mark_current_window();

        registers.set_window_base(2).unwrap();
        registers.mark_current_window();

        assert_eq!(registers.window_start(), 0b00000101);

        assert!(registers.is_window_active(0));
        assert!(registers.is_window_active(2));
        assert!(!registers.is_window_active(1));
    }

    #[test]
    fn test_clear_current_window() {
        let mut registers = RegisterFile::new();

        registers.set_window_start(0b00000101);
        registers.set_window_base(2).unwrap();

        registers.clear_current_window();

        assert_eq!(registers.window_start(), 0b00000001);
    }

    #[test]
    fn test_rotate_window() {
        let mut registers = RegisterFile::new();

        registers.set_window_base(2).unwrap();
        registers.rotate_window(2).unwrap();

        assert_eq!(registers.window_base(), 4);
    }

    #[test]
    fn test_rotate_window_wraps_around() {
        let mut registers = RegisterFile::new();

        registers.set_window_base(15).unwrap();
        registers.rotate_window(2).unwrap();

        assert_eq!(registers.window_base(), 1);
    }

    #[test]
    fn test_rotate_window_invalid_increment() {
        let mut registers = RegisterFile::new();

        assert!(registers.rotate_window(4).is_err());
    }
}
