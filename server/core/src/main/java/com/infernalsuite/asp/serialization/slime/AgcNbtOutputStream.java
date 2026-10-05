package com.infernalsuite.asp.serialization.slime;

import net.kyori.adventure.nbt.BinaryTagIO;
import net.kyori.adventure.nbt.CompoundBinaryTag;

import java.io.ByteArrayOutputStream;
import java.io.DataOutput;
import java.io.DataOutputStream;
import java.io.IOException;

/** Per-serialization buffer; never shared between world saves or threads. */
final class AgcNbtOutputStream extends ByteArrayOutputStream {
    // The OutputStream overload would allocate an 8 KiB BufferedOutputStream
    // for every compound. DataOutput emits the identical NBT into this buffer.
    private final DataOutputStream nbtOutput = new DataOutputStream(this);
    AgcNbtOutputStream(int initialCapacity) {
        super(initialCapacity);
    }

    /** Writes the existing ASP int-length/NBT format without a temporary tag byte array. */
    void writeCompoundTag(CompoundBinaryTag tag) throws IOException {
        int prefix = count;
        write(0);
        write(0);
        write(0);
        write(0);
        if (tag != null && !tag.isEmpty()) BinaryTagIO.writer().write(tag, (DataOutput) nbtOutput);
        int length = count - prefix - Integer.BYTES;
        // Use the current backing array: the NBT write may have grown it.
        buf[prefix] = (byte) (length >>> 24);
        buf[prefix + 1] = (byte) (length >>> 16);
        buf[prefix + 2] = (byte) (length >>> 8);
        buf[prefix + 3] = (byte) length;
    }
}
