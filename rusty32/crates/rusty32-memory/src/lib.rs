use std::fmt;

// --------------------------------------------------
// MEMORY REGION
// --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryType {
    Ram,
    Rom,
}

#[derive(Debug)]
pub struct MemoryRegion {
    pub name: String,
    pub start: u32,
    pub size: usize,
    pub memory_type: MemoryType,
    data: Vec<u8>,
}

impl MemoryRegion {
    pub fn new(name: impl Into<String>, start: u32, size: usize, memory_type: MemoryType) -> Self {
        Self {
            name: name.into(),
            start,
            size,
            memory_type,
            data: vec![0; size],
        }
    }

    fn contains(&self, address: u32) -> bool {
        let address = address as u64;
        let start = self.start as u64;
        let end = start + self.size as u64;

        address >= start && address < end
    }

    fn offset(&self, address: u32) -> usize {
        (address - self.start) as usize
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRegionInfo {
    pub name: String,
    pub start: u32,
    pub size: usize,
    pub memory_type: MemoryType,
}

// --------------------------------------------------
// MEMORY ERRORS
// --------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
pub enum MemoryError {
    UnmappedAddress(u32),
    ReadOnlyAddress(u32),
    InvalidAccessSize(usize),
    AddressOverflow,
    InvalidRomLoadAddress(u32),
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnmappedAddress(addr) => {
                write!(f, "Unmapped memory address: {:#010X}", addr)
            }
            Self::ReadOnlyAddress(addr) => {
                write!(f, "Attempted write to ROM: {:#010X}", addr)
            }
            Self::InvalidAccessSize(size) => {
                write!(f, "Invalid access size: {}", size)
            }
            Self::AddressOverflow => {
                write!(f, "Memory address overflow")
            }
            Self::InvalidRomLoadAddress(addr) => {
                write!(f, "ROM loading is not allowed at: {:#010X}", addr)
            }
        }
    }
}

impl std::error::Error for MemoryError {}

// --------------------------------------------------
// MEMORY BUS
// --------------------------------------------------

#[derive(Debug, Default)]
pub struct MemoryBus {
    regions: Vec<MemoryRegion>,
}

impl MemoryBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn map_region(&mut self, region: MemoryRegion) -> Result<(), MemoryError> {
        if region.size == 0 {
            return Err(MemoryError::InvalidAccessSize(0));
        }

        let new_start = region.start as u64;
        let new_end = new_start + region.size as u64;

        if new_end > (u32::MAX as u64 + 1) {
            return Err(MemoryError::AddressOverflow);
        }

        for existing in &self.regions {
            let old_start = existing.start as u64;
            let old_end = old_start + existing.size as u64;

            if new_start < old_end && old_start < new_end {
                return Err(MemoryError::UnmappedAddress(region.start));
            }
        }

        self.regions.push(region);
        self.regions.sort_by_key(|r| r.start);

        Ok(())
    }

    fn find_region(&self, address: u32) -> Result<&MemoryRegion, MemoryError> {
        self.regions
            .iter()
            .find(|region| region.contains(address))
            .ok_or(MemoryError::UnmappedAddress(address))
    }

    fn find_region_mut(&mut self, address: u32) -> Result<&mut MemoryRegion, MemoryError> {
        self.regions
            .iter_mut()
            .find(|region| region.contains(address))
            .ok_or(MemoryError::UnmappedAddress(address))
    }

    // Load program bytes into a mapped ROM region.
    // This is a loader operation, not a normal CPU memory write.
    pub fn load_rom(&mut self, address: u32, bytes: &[u8]) -> Result<(), MemoryError> {
        if bytes.is_empty() {
            return Err(MemoryError::InvalidAccessSize(0));
        }

        let region = self.find_region(address)?;

        if region.memory_type != MemoryType::Rom {
            return Err(MemoryError::InvalidRomLoadAddress(address));
        }

        let offset = region.offset(address);
        let end_offset = offset
            .checked_add(bytes.len())
            .ok_or(MemoryError::AddressOverflow)?;

        if end_offset > region.size {
            let last_address = address
                .checked_add((bytes.len() - 1) as u32)
                .ok_or(MemoryError::AddressOverflow)?;

            return Err(MemoryError::UnmappedAddress(last_address));
        }

        let region = self.find_region_mut(address)?;
        region.data[offset..end_offset].copy_from_slice(bytes);

        Ok(())
    }

    pub fn read_u8(&self, address: u32) -> Result<u8, MemoryError> {
        let region = self.find_region(address)?;
        let offset = region.offset(address);

        Ok(region.data[offset])
    }

    pub fn write_u8(&mut self, address: u32, value: u8) -> Result<(), MemoryError> {
        let region = self.find_region_mut(address)?;

        if region.memory_type == MemoryType::Rom {
            return Err(MemoryError::ReadOnlyAddress(address));
        }

        let offset = region.offset(address);
        region.data[offset] = value;

        Ok(())
    }

    pub fn read_u16(&self, address: u32) -> Result<u16, MemoryError> {
        let bytes = self.read_bytes(address, 2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub fn read_u32(&self, address: u32) -> Result<u32, MemoryError> {
        let bytes = self.read_bytes(address, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub fn write_u16(&mut self, address: u32, value: u16) -> Result<(), MemoryError> {
        self.write_bytes(address, &value.to_le_bytes())
    }

    pub fn write_u32(&mut self, address: u32, value: u32) -> Result<(), MemoryError> {
        self.write_bytes(address, &value.to_le_bytes())
    }

    pub fn read_bytes(&self, address: u32, size: usize) -> Result<Vec<u8>, MemoryError> {
        if size == 0 {
            return Err(MemoryError::InvalidAccessSize(0));
        }

        let mut result = Vec::with_capacity(size);

        for i in 0..size {
            let offset = u32::try_from(i).map_err(|_| MemoryError::AddressOverflow)?;
            let current = address
                .checked_add(offset)
                .ok_or(MemoryError::AddressOverflow)?;

            result.push(self.read_u8(current)?);
        }

        Ok(result)
    }

    pub fn write_bytes(&mut self, address: u32, bytes: &[u8]) -> Result<(), MemoryError> {
        if bytes.is_empty() {
            return Err(MemoryError::InvalidAccessSize(0));
        }

        // Validate the entire operation before writing anything.
        for i in 0..bytes.len() {
            let offset = u32::try_from(i).map_err(|_| MemoryError::AddressOverflow)?;
            let current = address
                .checked_add(offset)
                .ok_or(MemoryError::AddressOverflow)?;

            let region = self.find_region(current)?;

            if region.memory_type == MemoryType::Rom {
                return Err(MemoryError::ReadOnlyAddress(current));
            }
        }

        for (i, &byte) in bytes.iter().enumerate() {
            let offset = u32::try_from(i).map_err(|_| MemoryError::AddressOverflow)?;
            let current = address
                .checked_add(offset)
                .ok_or(MemoryError::AddressOverflow)?;

            self.write_u8(current, byte)?;
        }

        Ok(())
    }

    pub fn region_count(&self) -> usize {
        self.regions.len()
    }

    pub fn region_info(&self, address: u32) -> Result<MemoryRegionInfo, MemoryError> {
        let region = self.find_region(address)?;

        Ok(MemoryRegionInfo {
            name: region.name.clone(),
            start: region.start,
            size: region.size,
            memory_type: region.memory_type,
        })
    }

    pub fn is_mapped(&self, address: u32) -> bool {
        self.find_region(address).is_ok()
    }
}

// --------------------------------------------------
// MEMORY ACCESS INTERFACE
// --------------------------------------------------

pub trait MemoryAccess {
    fn read_u8(&self, address: u32) -> Result<u8, MemoryError>;
    fn write_u8(&mut self, address: u32, value: u8) -> Result<(), MemoryError>;
    fn read_u32(&self, address: u32) -> Result<u32, MemoryError>;
    fn write_u32(&mut self, address: u32, value: u32) -> Result<(), MemoryError>;
}

impl MemoryAccess for MemoryBus {
    fn read_u8(&self, address: u32) -> Result<u8, MemoryError> {
        MemoryBus::read_u8(self, address)
    }

    fn write_u8(&mut self, address: u32, value: u8) -> Result<(), MemoryError> {
        MemoryBus::write_u8(self, address, value)
    }

    fn read_u32(&self, address: u32) -> Result<u32, MemoryError> {
        MemoryBus::read_u32(self, address)
    }

    fn write_u32(&mut self, address: u32, value: u32) -> Result<(), MemoryError> {
        MemoryBus::write_u32(self, address, value)
    }
}

// --------------------------------------------------
// TESTS
// --------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const RAM_BASE: u32 = 0x3FFB0000;
    const ROM_BASE: u32 = 0x40000000;
    const REGION_SIZE: usize = 4096;

    fn create_bus() -> MemoryBus {
        let mut bus = MemoryBus::new();

        bus.map_region(MemoryRegion::new(
            "Internal RAM",
            RAM_BASE,
            REGION_SIZE,
            MemoryType::Ram,
        ))
        .unwrap();

        bus.map_region(MemoryRegion::new(
            "ROM",
            ROM_BASE,
            REGION_SIZE,
            MemoryType::Rom,
        ))
        .unwrap();

        bus
    }

    #[test]
    fn test_ram_write_and_read() {
        let mut bus = create_bus();

        bus.write_u8(RAM_BASE, 42).unwrap();

        assert_eq!(bus.read_u8(RAM_BASE).unwrap(), 42);
    }

    #[test]
    fn test_u32_little_endian() {
        let mut bus = create_bus();

        bus.write_u32(RAM_BASE, 0x12345678).unwrap();

        assert_eq!(bus.read_u32(RAM_BASE).unwrap(), 0x12345678);
        assert_eq!(bus.read_u8(RAM_BASE).unwrap(), 0x78);
    }

    #[test]
    fn test_rom_is_read_only() {
        let mut bus = create_bus();

        assert_eq!(
            bus.write_u8(ROM_BASE, 123),
            Err(MemoryError::ReadOnlyAddress(ROM_BASE))
        );
    }

    #[test]
    fn test_load_program_into_rom() {
        let mut bus = create_bus();
        let program = [0x11, 0x22, 0x33, 0x44];

        bus.load_rom(ROM_BASE, &program).unwrap();

        assert_eq!(bus.read_bytes(ROM_BASE, 4).unwrap(), program);
        assert_eq!(bus.read_u32(ROM_BASE).unwrap(), 0x44332211);
    }

    #[test]
    fn test_loaded_rom_remains_read_only() {
        let mut bus = create_bus();

        bus.load_rom(ROM_BASE, &[1, 2, 3, 4]).unwrap();

        assert_eq!(
            bus.write_u8(ROM_BASE, 9),
            Err(MemoryError::ReadOnlyAddress(ROM_BASE))
        );
    }

    #[test]
    fn test_rom_load_rejects_ram() {
        let mut bus = create_bus();

        assert_eq!(
            bus.load_rom(RAM_BASE, &[1, 2]),
            Err(MemoryError::InvalidRomLoadAddress(RAM_BASE))
        );
    }

    #[test]
    fn test_rom_load_rejects_unmapped_address() {
        let mut bus = create_bus();

        assert_eq!(
            bus.load_rom(0x50000000, &[1, 2]),
            Err(MemoryError::UnmappedAddress(0x50000000))
        );
    }

    #[test]
    fn test_rom_load_rejects_region_overflow() {
        let mut bus = create_bus();
        let result = bus.load_rom(ROM_BASE + REGION_SIZE as u32 - 2, &[1, 2, 3]);

        assert!(matches!(result, Err(MemoryError::UnmappedAddress(_))));
    }

    #[test]
    fn test_unmapped_address() {
        let bus = create_bus();

        assert_eq!(
            bus.read_u8(0x50000000),
            Err(MemoryError::UnmappedAddress(0x50000000))
        );
    }

    #[test]
    fn test_region_overlap() {
        let mut bus = MemoryBus::new();

        bus.map_region(MemoryRegion::new("RAM", 0x1000, 1024, MemoryType::Ram))
            .unwrap();

        let result = bus.map_region(MemoryRegion::new(
            "Another RAM",
            0x1100,
            1024,
            MemoryType::Ram,
        ));

        assert!(result.is_err());
    }

    #[test]
    fn test_zero_sized_region_is_rejected() {
        let mut bus = MemoryBus::new();

        assert_eq!(
            bus.map_region(MemoryRegion::new("Empty", 0x1000, 0, MemoryType::Ram)),
            Err(MemoryError::InvalidAccessSize(0))
        );
    }

    #[test]
    fn test_read_write_bytes() {
        let mut bus = create_bus();
        let data = [1, 2, 3, 4];

        bus.write_bytes(RAM_BASE, &data).unwrap();

        assert_eq!(bus.read_bytes(RAM_BASE, 4).unwrap(), data);
    }

    #[test]
    fn test_region_information() {
        let bus = create_bus();

        let info = bus.region_info(ROM_BASE).unwrap();

        assert_eq!(info.name, "ROM");
        assert_eq!(info.start, ROM_BASE);
        assert_eq!(info.size, REGION_SIZE);
        assert_eq!(info.memory_type, MemoryType::Rom);
    }

    #[test]
    fn test_is_mapped() {
        let bus = create_bus();

        assert!(bus.is_mapped(RAM_BASE));
        assert!(bus.is_mapped(ROM_BASE));
        assert!(!bus.is_mapped(0x50000000));
    }

    #[test]
    fn test_read_across_region_boundary_fails() {
        let bus = create_bus();

        assert!(
            bus.read_bytes(ROM_BASE + REGION_SIZE as u32 - 1, 2)
                .is_err()
        );
    }

    #[test]
    fn test_write_across_region_boundary_does_not_partially_write() {
        let mut bus = create_bus();
        let start = RAM_BASE + REGION_SIZE as u32 - 1;

        assert!(bus.write_bytes(start, &[0xAA, 0xBB]).is_err());
        assert_eq!(bus.read_u8(start).unwrap(), 0);
    }
}
