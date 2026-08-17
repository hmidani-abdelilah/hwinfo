use std::collections::HashMap;
use std::sync::LazyLock;

static PCI_VENDORS: LazyLock<HashMap<u32, &'static str>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert(0x1002, "AMD/ATI");
    m.insert(0x1022, "AMD");
    m.insert(0x10DE, "NVIDIA");
    m.insert(0x1080, "VIA");
    m.insert(0x1039, "SiS");
    m.insert(0x100B, "National Semiconductor");
    m.insert(0x10B0, "Palit Microsystems");
    m.insert(0x1458, "Gigabyte Technology");
    m.insert(0x1462, "MSI");
    m.insert(0x1569, "Micro-Star International");
    m.insert(0x1682, "XFX");
    m.insert(0x1849, "ASRock");
    m.insert(0x19DA, "ZOTAC");
    m.insert(0x1043, "ASUSTeK");
    m.insert(0x196E, "PNY");
    m.insert(0x3842, "EVGA");
    m.insert(0x1025, "Acer");
    m.insert(0x1028, "Dell");
    m.insert(0x103C, "HP");
    m.insert(0x1179, "Toshiba");
    m.insert(0x1133, "Digi International");
    m.insert(0x13F8, "Harmonic");
    m.insert(0x14C0, "Compex");
    m.insert(0x173B, "Altima");
    m.insert(0x1FC0, "Tandberg Storage");
    m.insert(0x8086, "Intel");
    m.insert(0x1106, "VIA Technologies");
    m.insert(0x1033, "NEC");
    m.insert(0x104A, "STMicroelectronics");
    m.insert(0x111D, "IDT");
    m.insert(0x11AB, "Marvell");
    m.insert(0x1180, "Ricoh");
    m.insert(0x1217, "O2Micro");
    m.insert(0x14E4, "Broadcom");
    m.insert(0x17CC, "Netronome");
    m.insert(0x1B21, "ASMedia Technology");
    m.insert(0x1D17, "Xilinx");
    m.insert(0x1F31, "Aquantia");
    m.insert(0x1F6B, "Red Hat");
    m.insert(0x1D6B, "Linux Foundation");
    m.insert(0x118C, "Uli Electronics");
    m.insert(0x12D8, "Pericom Semiconductor");
    m.insert(0x13A3, "Hifn");
    m.insert(0x13B1, "Linksys");
    m.insert(0x13D1, "Adaptec");
    m.insert(0x13F6, "C-Media Electronics");
    m.insert(0x1413, "Actions Semiconductor");
    m.insert(0x1447, "Cirrus Logic");
    m.insert(0x14A4, "Lite-On Technology");
    m.insert(0x14B7, "Lucent Technologies");
    m.insert(0x14C1, "Myricom");
    m.insert(0x14D2, "Titan Electronics");
    m.insert(0x14E1, "Conexant");
    m.insert(0x14F1, "Conexant Systems");
    m.insert(0x1524, "ENE Technology");
    m.insert(0x152B, "ALi");
    m.insert(0x1543, "California Micro Devices");
    m.insert(0x15AD, "VMware");
    m.insert(0x15B6, "QLogic");
    m.insert(0x15BC, "Agilent Technologies");
    m.insert(0x15D9, "Super Micro Computer");
    m.insert(0x15E2, "Motorola");
    m.insert(0x1631, "Packard Bell");
    m.insert(0x1637, "LSI Logic");
    m.insert(0x1657, "Brocade Communications Systems");
    m.insert(0x1668, "Aculab");
    m.insert(0x168A, "Ungerman-Bass");
    m.insert(0x1695, "EPoX Computer");
    m.insert(0x16AE, "KUKA");
    m.insert(0x16C6, "National Semiconductor");
    m.insert(0x16D5, "Adaptec");
    m.insert(0x16DF, "Portal Player");
    m.insert(0x16E3, "Linear Technology");
    m.insert(0x1725, "Vitesse Semiconductor");
    m.insert(0x1734, "Fujitsu Siemens");
    m.insert(0x1737, "Cisco Systems");
    m.insert(0x1743, "Motorola");
    m.insert(0x1775, "General Electric");
    m.insert(0x1793, "FIC");
    m.insert(0x17A0, "Genesys Logic");
    m.insert(0x17AA, "Lenovo");
    m.insert(0x17C0, "Wistron");
    m.insert(0x17CB, "Airoha Technology");
    m.insert(0x17CF, "Z-Com");
    m.insert(0x1814, "Ralink Technology");
    m.insert(0x182C, "Ralink Technology");
    m.insert(0x1830, "Emulex");
    m.insert(0x1838, "NetLogic Microsystems");
    m.insert(0x184A, "AVerMedia Technologies");
    m.insert(0x185B, "Compaq Computer");
    m.insert(0x1864, "SILICON MOTION");
    m.insert(0x1876, "Atheros Communications");
    m.insert(0x1888, "Varisys");
    m.insert(0x1892, "VIA Networking Technologies");
    m.insert(0x1896, "BROADCOM");
    m.insert(0x18AC, "DViCO");
    m.insert(0x18B8, "Ammasso");
    m.insert(0x18C8, "PMC-Sierra");
    m.insert(0x18CA, "XGI Technology");
    m.insert(0x18D2, "Sitecom");
    m.insert(0x18DD, "Artop Electric");
    m.insert(0x18E8, "Quantum Design");
    m.insert(0x1904, "Ralink Technology");
    m.insert(0x1912, "Renesas Technology");
    m.insert(0x1916, "ZyXEL Communications");
    m.insert(0x1923, "TerraTec Electronic");
    m.insert(0x1924, "ATEN International");
    m.insert(0x192E, "Conexant");
    m.insert(0x1931, "Option International");
    m.insert(0x1943, "Siano Mobile Silicon");
    m.insert(0x1954, "Oneac");
    m.insert(0x1956, "Avid Technology");
    m.insert(0x1969, "Qualcomm Atheros");
    m.insert(0x196A, "Neterion");
    m.insert(0x1971, "AGEIA Technologies");
    m.insert(0x1974, "Star Semiconductor");
    m.insert(0x1976, "TRENDnet");
    m.insert(0x197B, "JMicron Technology");
    m.insert(0x1987, "Phison Electronics");
    m.insert(0x1989, "Mellanox Technologies");
    m.insert(0x19A2, "Emulex");
    m.insert(0x19A6, "Brocade");
    m.insert(0x19AA, "Lexar Media");
    m.insert(0x19AC, "Gateway");
    m.insert(0x19B6, "Infineon Technologies");
    m.insert(0x19BE, "Kingston Technology");
    m.insert(0x19C1, "Exar");
    m.insert(0x19C3, "Hitachi");
    m.insert(0x19CB, "NetApp");
    m.insert(0x19D4, "Quanta Computer");
    m.insert(0x19DA, "ZOTAC International");
    m.insert(0x19E2, "Avid Technology");
    m.insert(0x19E7, "NETGEAR");
    m.insert(0x19F9, "Brocade");
    m.insert(0x1A03, "ASPEED Technology");
    m.insert(0x1A05, "Delta Electronics");
    m.insert(0x1A08, "ELSA");
    m.insert(0x1A0A, "Linux Foundation");
    m.insert(0x1A1D, "Gemtek Technology");
    m.insert(0x1A2E, "Zoom Technologies");
    m.insert(0x1A30, "Trust Technologies");
    m.insert(0x1A32, "RadiSys");
    m.insert(0x1A3B, "AzureWave");
    m.insert(0x1A56, "Ralink Technology");
    m.insert(0x1A57, "Ralink Technology");
    m.insert(0x1A5C, "Ralink Technology");
    m.insert(0x1A5D, "Foxconn International");
    m.insert(0x1A70, "ZyXEL Communications");
    m.insert(0x1A73, "ZyXEL Communications");
    m.insert(0x1A7B, "Ralink Technology");
    m.insert(0x1AB6, "CalDigit");
    m.insert(0x1AB8, "Parallels");
    m.insert(0x1AC1, "Tektronix");
    m.insert(0x1AD3, "Achronix Semiconductor");
    m.insert(0x1AD7, "Avid Technology");
    m.insert(0x1ADD, "Bi-Link Systems");
    m.insert(0x1AE0, "Google");
    m.insert(0x1AE3, "Atheros Communications");
    m.insert(0x1AE8, "Siemens");
    m.insert(0x1AE9, "Siemens");
    m.insert(0x1AEC, "Wolfson Microelectronics");
    m.insert(0x1AF4, "Red Hat");
    m.insert(0x1B03, "Magnia");
    m.insert(0x1B05, "Microsemi");
    m.insert(0x1B08, "Hitachi");
    m.insert(0x1B13, "Qualcomm");
    m.insert(0x1B21, "ASMedia Technology");
    m.insert(0x1B36, "Red Hat");
    m.insert(0x1B37, "UAVCAN");
    m.insert(0x1B3B, "Broadcom");
    m.insert(0x1B42, "Sikorsky Aircraft");
    m.insert(0x1B47, "Numascale");
    m.insert(0x1B4B, "Marvell Technology Group");
    m.insert(0x1B4C, "Giga-byte Technology");
    m.insert(0x1B55, "NetUP");
    m.insert(0x1B5A, "NetUP");
    m.insert(0x1B66, "Deltacast");
    m.insert(0x1B6F, "Renesas Electronics");
    m.insert(0x1B73, "Fresco Logic");
    m.insert(0x1B74, "D-Link");
    m.insert(0x1B85, "OCZ Technology Group");
    m.insert(0x1B94, "Schneider Electric");
    m.insert(0x1B96, "NETGEAR");
    m.insert(0x1BAD, "ReFLEX CES");
    m.insert(0x1BB0, "Schnell");
    m.insert(0x1BB1, "Teradata");
    m.insert(0x1BB3, "Broadcom");
    m.insert(0x1BB5, "Quantum Controls");
    m.insert(0x1BB7, "Savox Communications");
    m.insert(0x1BBE, "Star Bridge");
    m.insert(0x1BC0, "KUKA");
    m.insert(0x1BCF, "NEC");
    m.insert(0x1BD0, "Astronics");
    m.insert(0x1BD4, "Auvitek");
    m.insert(0x1BDC, "Dell");
    m.insert(0x1BE0, "Siemens");
    m.insert(0x1BE1, "Catapult Communications");
    m.insert(0x1BE7, "LSI");
    m.insert(0x1BEC, "Brooks Automation");
    m.insert(0x1BED, "Exar");
    m.insert(0x1BF0, "TENET");
    m.insert(0x1BF4, "Virtium Technology");
    m.insert(0x1BF5, "Neterion");
    m.insert(0x1BF8, "Curtiss-Wright Controls");
    m.insert(0x1BFB, "Zarlink Semiconductor");
    m.insert(0x1C00, "NXP Semiconductors");
    m.insert(0x1C05, "Emulex");
    m.insert(0x1C1C, "Emulex");
    m.insert(0x1C20, "Brocade");
    m.insert(0x1C28, "Dell");
    m.insert(0x1C2A, "Astronics");
    m.insert(0x1C31, "LSI");
    m.insert(0x1C32, "Brocade");
    m.insert(0x1C33, "Brocade");
    m.insert(0x1C34, "Brocade");
    m.insert(0x1C36, "Brocade");
    m.insert(0x1C37, "Brocade");
    m.insert(0x1C3C, "Intel");
    m.insert(0x1C58, "Huawei Technologies");
    m.insert(0x1C5B, "Huawei Technologies");
    m.insert(0x1C5C, "Huawei Technologies");
    m.insert(0x1C5D, "Huawei Technologies");
    m.insert(0x1C5E, "Huawei Technologies");
    m.insert(0x1C5F, "Huawei Technologies");
    m.insert(0x1C63, "Emulex");
    m.insert(0x1C67, "Cray");
    m.insert(0x1C76, "Cray");
    m.insert(0x1C7E, "Brocade");
    m.insert(0x1C7F, "Brocade");
    m.insert(0x1C8A, "Mellanox Technologies");
    m.insert(0x1C8C, "LSI");
    m.insert(0x1CB0, "Dell");
    m.insert(0x1CC1, "Adaptec (ACARD)");
    m.insert(0x1CC4, "Micron Technology");
    m.insert(0x1CC5, "Micron Technology");
    m.insert(0x1CC7, "Micron Technology");
    m.insert(0x1CC8, "Micron Technology");
    m.insert(0x1CCA, "Micron Technology");
    m.insert(0x1CCB, "Micron Technology");
    m.insert(0x1CCD, "Micron Technology");
    m.insert(0x1CD2, "Seagate Technology");
    m.insert(0x1CD3, "LSI");
    m.insert(0x1CD4, "Emulex");
    m.insert(0x1CD5, "Emulex");
    m.insert(0x1CD6, "Emulex");
    m.insert(0x1CD7, "Emulex");
    m.insert(0x1CD8, "Emulex");
    m.insert(0x1CD9, "Emulex");
    m.insert(0x1CDA, "Emulex");
    m.insert(0x1CDB, "Emulex");
    m.insert(0x1CDC, "Emulex");
    m.insert(0x1CDD, "Emulex");
    m.insert(0x1CE1, "Semtech");
    m.insert(0x1CE4, "Mellanox Technologies");
    m.insert(0x1CE5, "Mellanox Technologies");
    m.insert(0x1CE6, "Mellanox Technologies");
    m.insert(0x1CE7, "Mellanox Technologies");
    m.insert(0x1CE8, "Mellanox Technologies");
    m.insert(0x1CE9, "Mellanox Technologies");
    m.insert(0x1CEA, "Mellanox Technologies");
    m.insert(0x1CEB, "Mellanox Technologies");
    m.insert(0x1CEC, "Mellanox Technologies");
    m.insert(0x1CED, "Mellanox Technologies");
    m.insert(0x1CEE, "Mellanox Technologies");
    m.insert(0x1CEF, "Mellanox Technologies");
    m.insert(0x1CF0, "Mellanox Technologies");
    m.insert(0x1CF5, "Microsemi");
    m.insert(0x1D00, "Emulex");
    m.insert(0x1D01, "Emulex");
    m.insert(0x1D02, "Emulex");
    m.insert(0x1D04, "Emulex");
    m.insert(0x1D08, "Brocade");
    m.insert(0x1D0F, "Amazon.com");
    m.insert(0x1D10, "Emulex");
    m.insert(0x1D13, "PMC-Sierra");
    m.insert(0x1D14, "PMC-Sierra");
    m.insert(0x1D17, "Xilinx");
    m.insert(0x1D18, "Renesas Technology");
    m.insert(0x1D1B, "NetApp");
    m.insert(0x1D1D, "Xilinx");
    m.insert(0x1D1E, "Emulex");
    m.insert(0x1D1F, "Emulex");
    m.insert(0x1D21, "Huawei Technologies");
    m.insert(0x1D22, "Huawei Technologies");
    m.insert(0x1D23, "Huawei Technologies");
    m.insert(0x1D24, "Emulex");
    m.insert(0x1D25, "Emulex");
    m.insert(0x1D26, "Emulex");
    m.insert(0x1D27, "Emulex");
    m.insert(0x1D28, "PMC-Sierra");
    m.insert(0x1D29, "PMC-Sierra");
    m.insert(0x1D2A, "PMC-Sierra");
    m.insert(0x1D2B, "PMC-Sierra");
    m.insert(0x1D31, "Cray");
    m.insert(0x1D32, "PMC-Sierra");
    m.insert(0x1D33, "PMC-Sierra");
    m.insert(0x1D34, "PMC-Sierra");
    m.insert(0x1D36, "NetApp");
    m.insert(0x1D37, "NetApp");
    m.insert(0x1D38, "NetApp");
    m.insert(0x1D39, "NetApp");
    m.insert(0x1D3A, "NetApp");
    m.insert(0x1D3B, "NetApp");
    m.insert(0x1D3C, "NetApp");
    m.insert(0x1D3D, "NetApp");
    m.insert(0x1D60, "PMC-Sierra");
    m.insert(0x1D61, "PMC-Sierra");
    m.insert(0x1D62, "PMC-Sierra");
    m.insert(0x1D63, "PMC-Sierra");
    m.insert(0x1D64, "PMC-Sierra");
    m.insert(0x1D65, "PMC-Sierra");
    m.insert(0x1D67, "PMC-Sierra");
    m.insert(0x1D68, "PMC-Sierra");
    m.insert(0x1D69, "PMC-Sierra");
    m.insert(0x1D6A, "PMC-Sierra");
    m.insert(0x1D6B, "Linux Foundation");
    m.insert(0x1D6C, "Linux Foundation");
    m.insert(0x1D6D, "Linux Foundation");
    m.insert(0x1D6E, "Linux Foundation");
    m.insert(0x1D6F, "Linux Foundation");
    m.insert(0x1D70, "Linux Foundation");
    m.insert(0x1D71, "PMC-Sierra");
    m.insert(0x1D72, "PMC-Sierra");
    m.insert(0x1D73, "PMC-Sierra");
    m.insert(0x1D74, "PMC-Sierra");
    m.insert(0x1D75, "PMC-Sierra");
    m.insert(0x1D76, "PMC-Sierra");
    m.insert(0x1D77, "PMC-Sierra");
    m.insert(0x1D78, "PMC-Sierra");
    m.insert(0x1D79, "PMC-Sierra");
    m.insert(0x1D7A, "PMC-Sierra");
    m.insert(0x1D7B, "PMC-Sierra");
    m.insert(0x1D7C, "PMC-Sierra");
    m.insert(0x1D7D, "PMC-Sierra");
    m.insert(0x1D7E, "PMC-Sierra");
    m.insert(0x1D7F, "PMC-Sierra");
    m.insert(0x1D80, "Cray");
    m.insert(0x1D84, "Cray");
    m.insert(0x1D85, "NetApp");
    m.insert(0x1D87, "NetApp");
    m.insert(0x1D89, "Xilinx");
    m.insert(0x1D8B, "Xilinx");
    m.insert(0x1D8C, "Xilinx");
    m.insert(0x1D8D, "LSI");
    m.insert(0x1D8E, "Xilinx");
    m.insert(0x1D90, "Xilinx");
    m.insert(0x1D92, "Microchip Technology");
    m.insert(0x1D93, "Microchip Technology");
    m.insert(0x1D94, "Microchip Technology");
    m.insert(0x1D95, "Microchip Technology");
    m.insert(0x1D96, "Microchip Technology");
    m.insert(0x1D97, "Microchip Technology");
    m.insert(0x1D98, "Microchip Technology");
    m.insert(0x1D99, "Microchip Technology");
    m.insert(0x1D9A, "Microchip Technology");
    m.insert(0x1D9B, "Xilinx");
    m.insert(0x1D9C, "Xilinx");
    m.insert(0x1D9D, "Xilinx");
    m.insert(0x1D9E, "Xilinx");
    m.insert(0x1D9F, "Xilinx");
    m.insert(0x1DA0, "Xilinx");
    m.insert(0x1DA1, "Xilinx");
    m.insert(0x1DA2, "Microchip Technology");
    m.insert(0x1DA3, "Microchip Technology");
    m.insert(0x1DA5, "Microchip Technology");
    m.insert(0x1DA6, "Microchip Technology");
    m.insert(0x1DA7, "Microchip Technology");
    m.insert(0x1DA8, "Microchip Technology");
    m.insert(0x1DA9, "Microchip Technology");
    m.insert(0x1DAA, "Microchip Technology");
    m.insert(0x1DAB, "Microchip Technology");
    m.insert(0x1DAC, "Microchip Technology");
    m.insert(0x1DAD, "Microchip Technology");
    m.insert(0x1DAE, "Microchip Technology");
    m.insert(0x1DAF, "Microchip Technology");
    m.insert(0x1DB0, "Microchip Technology");
    m.insert(0x1DB1, "Microchip Technology");
    m.insert(0x1DB2, "Microchip Technology");
    m.insert(0x1DB3, "Microchip Technology");
    m.insert(0x1DB4, "Microchip Technology");
    m.insert(0x1DB5, "Microchip Technology");
    m.insert(0x1DB6, "Microchip Technology");
    m.insert(0x1DB7, "Microchip Technology");
    m.insert(0x1DB8, "Microchip Technology");
    m.insert(0x1DB9, "Microchip Technology");
    m.insert(0x1DBA, "Microchip Technology");
    m.insert(0x1DBB, "Microchip Technology");
    m.insert(0x1DBC, "Microchip Technology");
    m.insert(0x1DBD, "Microchip Technology");
    m.insert(0x1DBE, "Microchip Technology");
    m.insert(0x1DBF, "Microchip Technology");
    m.insert(0x1DC0, "Microchip Technology");
    m.insert(0x1DC1, "Microchip Technology");
    m.insert(0x1DC2, "Microchip Technology");
    m.insert(0x1DC3, "Microchip Technology");
    m.insert(0x1DC4, "Microchip Technology");
    m.insert(0x1DC5, "Microchip Technology");
    m.insert(0x1DC6, "Microchip Technology");
    m.insert(0x1DC7, "Microchip Technology");
    m.insert(0x1DC8, "Microchip Technology");
    m.insert(0x1DC9, "Microchip Technology");
    m.insert(0x1DCA, "Microchip Technology");
    m.insert(0x1DCB, "Microchip Technology");
    m.insert(0x1DCC, "Microchip Technology");
    m.insert(0x1DCD, "Microchip Technology");
    m.insert(0x1DCE, "Microchip Technology");
    m.insert(0x1DCF, "Microchip Technology");
    m.insert(0x1DD0, "Microchip Technology");
    m.insert(0x1DD1, "Microchip Technology");
    m.insert(0x1DD2, "Microchip Technology");
    m.insert(0x1DD3, "Microchip Technology");
    m.insert(0x1DD4, "Microchip Technology");
    m.insert(0x1DD5, "Microchip Technology");
    m.insert(0x1DD6, "Microchip Technology");
    m.insert(0x1DD7, "Microchip Technology");
    m.insert(0x1DD8, "Microchip Technology");
    m.insert(0x1DD9, "Microchip Technology");
    m.insert(0x1DDA, "Microchip Technology");
    m.insert(0x1DDB, "Microchip Technology");
    m.insert(0x1DDC, "Microchip Technology");
    m.insert(0x1DDD, "Microchip Technology");
    m.insert(0x1DDE, "Microchip Technology");
    m.insert(0x1DDF, "Microchip Technology");
    m.insert(0x1DE0, "Microchip Technology");
    m.insert(0x1DE1, "Microchip Technology");
    m.insert(0x1DE2, "Microchip Technology");
    m.insert(0x1DE3, "Microchip Technology");
    m.insert(0x1DE4, "Microchip Technology");
    m.insert(0x1DE5, "Microchip Technology");
    m.insert(0x1DE6, "Microchip Technology");
    m.insert(0x1DE7, "Microchip Technology");
    m.insert(0x1DE8, "Microchip Technology");
    m.insert(0x1DE9, "Microchip Technology");
    m.insert(0x1DEA, "Microchip Technology");
    m.insert(0x1DEB, "Microchip Technology");
    m.insert(0x1DEC, "Microchip Technology");
    m.insert(0x1DED, "Microchip Technology");
    m.insert(0x1DEE, "Microchip Technology");
    m.insert(0x1DEF, "Microchip Technology");
    m.insert(0x1DF0, "Microchip Technology");
    m.insert(0x1DF1, "Microchip Technology");
    m.insert(0x1DF2, "Microchip Technology");
    m.insert(0x1DF3, "Microchip Technology");
    m.insert(0x1DF4, "Microchip Technology");
    m.insert(0x1DF5, "Microchip Technology");
    m.insert(0x1DF6, "Microchip Technology");
    m.insert(0x1DF7, "Microchip Technology");
    m.insert(0x1DF8, "Microchip Technology");
    m.insert(0x1DF9, "Microchip Technology");
    m.insert(0x1DFA, "Microchip Technology");
    m.insert(0x1DFB, "Microchip Technology");
    m.insert(0x1DFC, "Microchip Technology");
    m.insert(0x1DFD, "Microchip Technology");
    m.insert(0x1DFE, "Microchip Technology");
    m.insert(0x1DFF, "Microchip Technology");
    m
});

pub fn resolve_pci_vendor(vendor_id: u32) -> &'static str {
    PCI_VENDORS.get(&vendor_id).unwrap_or(&"Unknown")
}

#[allow(dead_code)]
pub fn resolve_pci_device(vendor_id: u32, device_id: u32) -> String {
    let vendor = resolve_pci_vendor(vendor_id);
    format!("{vendor} [0x{vendor_id:04X}:0x{device_id:04X}]")
}

pub fn resolve_pnp_id(pnp_id: &str) -> String {
    match pnp_id {
        "VEN_8086" => "Intel".to_string(),
        "VEN_10DE" => "NVIDIA".to_string(),
        "VEN_1002" => "AMD/ATI".to_string(),
        "VEN_1022" => "AMD".to_string(),
        "VEN_1106" => "VIA Technologies".to_string(),
        "VEN_1039" => "SiS".to_string(),
        "VEN_10B9" => "ALi".to_string(),
        "VEN_100B" => "National Semiconductor".to_string(),
        "VEN_14E4" => "Broadcom".to_string(),
        "VEN_1180" => "Ricoh".to_string(),
        "VEN_11AB" => "Marvell".to_string(),
        "VEN_1B21" => "ASMedia Technology".to_string(),
        "VEN_197B" => "JMicron Technology".to_string(),
        "VEN_1987" => "Phison Electronics".to_string(),
        "VEN_1BB5" => "NetApp".to_string(),
        "VEN_14A4" => "Lite-On Technology".to_string(),
        "VEN_1BC1" => "Kingston Technology".to_string(),
        "VEN_1C5C" => "SK Hynix".to_string(),
        "VEN_144D" => "Samsung Electronics".to_string(),
        "VEN_AD00" => "ADATA Technology".to_string(),
        "VEN_CC53" => "Crucial Technology".to_string(),
        _ => {
            if let Some(rest) = pnp_id.strip_prefix("VEN_") {
                let hex_part = rest.split_once('&').map_or(rest, |(h, _)| h);
                if let Ok(vid) = u32::from_str_radix(hex_part, 16) {
                    return resolve_pci_vendor(vid).to_string();
                }
            }
            "Unknown".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vendor_resolves() {
        assert_eq!(resolve_pci_vendor(0x8086), "Intel");
        assert_eq!(resolve_pci_vendor(0x10DE), "NVIDIA");
        assert_eq!(resolve_pci_vendor(0x1002), "AMD/ATI");
    }

    #[test]
    fn unknown_vendor_returns_unknown() {
        assert_eq!(resolve_pci_vendor(0xFFFF), "Unknown");
    }

    #[test]
    fn resolve_pnp_id_ven_prefix() {
        let name = resolve_pnp_id("VEN_8086&DEV_15B8");
        assert!(name.contains("Intel"));
    }
}