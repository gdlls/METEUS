package io.github.togar2.pvp.feature.cooldown;

import io.github.togar2.pvp.enums.Tool;
import io.github.togar2.pvp.feature.attack.VanillaAttackFeature;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.attribute.AttributeModifier;
import org.junit.Test;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Map;

import static org.junit.Assert.assertEquals;

public class VanillaCombatAlignmentTest {
	private static final double EPSILON = 1.0E-6;

	@Test
	public void weaponAttackSpeedsMatchModernJavaCombat() throws Exception {
		assertAttackSpeed(Tool.DIAMOND_SWORD, 1.6);
		assertAttackSpeed(Tool.NETHERITE_SWORD, 1.6);
		assertAttackSpeed(Tool.WOODEN_AXE, 0.8);
		assertAttackSpeed(Tool.STONE_AXE, 0.8);
		assertAttackSpeed(Tool.COPPER_AXE, 0.8);
		assertAttackSpeed(Tool.IRON_AXE, 0.9);
		assertAttackSpeed(Tool.DIAMOND_AXE, 1.0);
		assertAttackSpeed(Tool.NETHERITE_AXE, 1.0);
		assertAttackSpeed(Tool.WOODEN_SPEAR, 1.538461566);
		assertAttackSpeed(Tool.NETHERITE_SPEAR, 0.869565248);
		assertAttackSpeed(Tool.TRIDENT, 1.1);
		assertAttackSpeed(Tool.MACE, 0.6);
	}

	@Test
	public void attackCooldownUsesVanillaHalfTickOffset() {
		double swordAttackSpeed = 1.6;
		double firstTickProgress = VanillaAttackCooldownFeature.calculateAttackCooldownProgress(0, swordAttackSpeed);
		assertEquals(0.04, firstTickProgress, EPSILON);
		assertEquals(0.20128, attackDamageMultiplier(firstTickProgress), EPSILON);
		assertEquals(1.0, VanillaAttackCooldownFeature.calculateAttackCooldownProgress(12, swordAttackSpeed), EPSILON);
	}

	@Test
	public void maceSmashConstantsMatchVanillaJava() throws Exception {
		assertEquals(1.5, privateDoubleConstant("MACE_MIN_SMASH_FALL_DISTANCE"), EPSILON);
		assertEquals(3.5, privateDoubleConstant("MACE_KNOCKBACK_RANGE"), EPSILON);
		assertEquals(0.7, privateDoubleConstant("MACE_KNOCKBACK_POWER"), EPSILON);
		assertEquals(5.0, privateDoubleConstant("MACE_STRONG_KNOCKBACK_FALL_DISTANCE"), EPSILON);
	}

	@Test
	public void windBurstLaunchTargetsSevenBlocksPerLevel() throws Exception {
		Method method = VanillaAttackFeature.class.getDeclaredMethod("getWindBurstVelocity", int.class);
		method.setAccessible(true);
		assertEquals(1.099, (double) method.invoke(null, 1), EPSILON);
		assertEquals(1.627, (double) method.invoke(null, 2), EPSILON);
		assertEquals(2.057, (double) method.invoke(null, 3), EPSILON);
	}

	private static void assertAttackSpeed(Tool tool, double expectedAttackSpeed) throws Exception {
		AttributeModifier modifier = attributeModifier(tool, Attribute.ATTACK_SPEED);
		assertEquals(expectedAttackSpeed, Attribute.ATTACK_SPEED.defaultValue() + modifier.amount(), EPSILON);
	}

	@SuppressWarnings("unchecked")
	private static AttributeModifier attributeModifier(Tool tool, Attribute attribute) throws Exception {
		Field field = Tool.class.getDeclaredField("attributeModifiers");
		field.setAccessible(true);
		Map<Attribute, AttributeModifier> modifiers = (Map<Attribute, AttributeModifier>) field.get(tool);
		return modifiers.get(attribute);
	}
	
	private static double attackDamageMultiplier(double cooldownProgress) {
		return 0.2 + cooldownProgress * cooldownProgress * 0.8;
	}

	private static double privateDoubleConstant(String name) throws Exception {
		Field field = VanillaAttackFeature.class.getDeclaredField(name);
		field.setAccessible(true);
		Object value = field.get(null);
		return ((Number) value).doubleValue();
	}
}
