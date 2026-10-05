package com.infernalsuite.asp.skeleton;

import com.google.common.collect.Interner;
import com.google.common.collect.Interners;
import com.infernalsuite.asp.api.utils.NibbleArray;
import net.kyori.adventure.nbt.CompoundBinaryTag;

import java.util.Arrays;

/**
 * METEUS AGC - one copy of each distinct piece of unloaded chunk data read from world files.
 *
 * <p>A slime world keeps every chunk that is not loaded as section data (block palette and
 * states, biomes, light). Arena templates repeat themselves heavily - all-air sections, fully
 * lit sky light, the same map under several arena names - and every arena world held its own
 * copy (measured: ~55,000 sections and ~12,000 light arrays in an idle BedWars worker). The
 * data is never modified in place (NBT tags are immutable; light arrays are copied before the
 * light engine takes them, see SlimeChunkConverter), so identical pieces are shared. The
 * interners hold them weakly: data no loaded world refers to any more is collected.
 */
public final class AgcSectionInterner {

    private static final boolean ENABLED = !Boolean.getBoolean("agc.slime.no-intern");
    private static final Interner<CompoundBinaryTag> TAGS = Interners.newWeakInterner();
    private static final Interner<SharedNibbleArray> LIGHT = Interners.newWeakInterner();

    private AgcSectionInterner() {
    }

    public static CompoundBinaryTag tag(final CompoundBinaryTag tag) {
        return ENABLED && tag != null ? TAGS.intern(tag) : tag;
    }

    public static NibbleArray light(final byte[] bytes) {
        return ENABLED ? LIGHT.intern(new SharedNibbleArray(bytes)) : new NibbleArray(bytes);
    }

    /** Read-only light data, equal by content; a clone of it is itself. */
    public static final class SharedNibbleArray extends NibbleArray {
        private final int hash;

        SharedNibbleArray(final byte[] backing) {
            super(backing);
            this.hash = Arrays.hashCode(backing);
        }

        @Override
        public void set(final int index, final int value) {
            throw new UnsupportedOperationException("shared slime light data is read-only; clone the section's data first");
        }

        @Override
        public NibbleArray clone() {
            return this; // immutable
        }

        @Override
        public boolean equals(final Object other) {
            return other == this || other instanceof SharedNibbleArray shared && shared.hash == this.hash
                && Arrays.equals(shared.getBacking(), this.getBacking());
        }

        @Override
        public int hashCode() {
            return this.hash;
        }
    }
}
