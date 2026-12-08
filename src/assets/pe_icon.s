// PE IMAGE_RESOURCE_DIRECTORY trees. Language 0 is neutral.
// Directory offsets are .rsrc-relative; payload addresses use COFF RVA fixups.
.section .rsrc,"dr"
.p2align 2
.Lresource_root:
.long 0, 0
.short 0, 0, 0, 2
.long 3, (.Licon_type - .Lresource_root) + 0x80000000
.long 14, (.Lgroup_type - .Lresource_root) + 0x80000000
.Licon_type:
.long 0, 0
.short 0, 0, 0, 4
.long 1, (.Licon_lang_1 - .Lresource_root) + 0x80000000
.long 2, (.Licon_lang_2 - .Lresource_root) + 0x80000000
.long 3, (.Licon_lang_3 - .Lresource_root) + 0x80000000
.long 4, (.Licon_lang_4 - .Lresource_root) + 0x80000000
.Lgroup_type:
.long 0, 0
.short 0, 0, 0, 1
.long 1, (.Lgroup_lang - .Lresource_root) + 0x80000000
.Licon_lang_1:
.long 0, 0
.short 0, 0, 0, 1
.long 0, .Licon_data_1 - .Lresource_root
.Licon_lang_2:
.long 0, 0
.short 0, 0, 0, 1
.long 0, .Licon_data_2 - .Lresource_root
.Licon_lang_3:
.long 0, 0
.short 0, 0, 0, 1
.long 0, .Licon_data_3 - .Lresource_root
.Licon_lang_4:
.long 0, 0
.short 0, 0, 0, 1
.long 0, .Licon_data_4 - .Lresource_root
.Lgroup_lang:
.long 0, 0
.short 0, 0, 0, 1
.long 0, .Lgroup_data - .Lresource_root
.Licon_data_1:
.rva .Licon_file + 70
.long 1128, 0, 0
.Licon_data_2:
.rva .Licon_file + 1198
.long 4264, 0, 0
.Licon_data_3:
.rva .Licon_file + 5462
.long 9640, 0, 0
.Licon_data_4:
.rva .Licon_file + 15102
.long 270376, 0, 0
.Lgroup_data:
.rva .Licon_group
.long .Licon_group_end - .Licon_group, 0, 0
.Licon_group:
.short 0, 1, 4
.byte 16, 16, 0, 0
.short 1, 32
.long 1128
.short 1
.byte 32, 32, 0, 0
.short 1, 32
.long 4264
.short 2
.byte 48, 48, 0, 0
.short 1, 32
.long 9640
.short 3
.byte 0, 0, 0, 0
.short 1, 32
.long 270376
.short 4
.Licon_group_end:
.p2align 2
.Licon_file:
app_icon_bytes
