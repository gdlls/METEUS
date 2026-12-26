"""Korean names of the items 1.20.4 lacks (`vanilla-26.4.1/names_ko.json`).

    python3 -I tools/data26/names_ko.py DIR/26.4.1/summary/assets/lang/data.json

An older client shows such an item as its ViaBackwards substitute; the server sends the name of
the real one along. The names are the official ones as far as the 26.4.1 language file has
them; the rest (26.3 and 26.4 were not translated yet) is written here in the same style.
"""
import json
import os
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../data")
COLORS = {
    "white": "하얀색", "orange": "주황색", "magenta": "자홍색", "light_blue": "하늘색",
    "yellow": "노란색", "lime": "연두색", "pink": "분홍색", "gray": "회색",
    "light_gray": "회백색", "cyan": "청록색", "purple": "보라색", "blue": "파란색",
    "brown": "갈색", "green": "초록색", "red": "빨간색", "black": "검은색",
}
SHAPES = {"_slab": " 반 블록", "_stairs": " 계단", "_wall": " 담장"}
BASES = {
    "calcite": "방해석", "polished_calcite": "윤나는 방해석", "polished_calcite_brick": "윤나는 방해석 벽돌",
    "packed_ice_brick": "꽁꽁 언 얼음 벽돌", "snow_brick": "눈 벽돌",
}
OWN = {
    "brittle_ice": "살얼음", "ice_ball": "얼음 공", "icicle": "고드름", "ice_crystal": "얼음 수정",
    "calcite_pillar": "방해석 기둥", "polished_calcite_bricks": "윤나는 방해석 벽돌",
    "polished_calcite": "윤나는 방해석", "packed_ice_bricks": "꽁꽁 언 얼음 벽돌",
    "chiseled_packed_ice": "조각된 꽁꽁 언 얼음", "chiseled_soulshale": "조각된 영혼암",
    "snow_bricks": "눈 벽돌", "frostbite_spawn_egg": "프로스트바이트 생성 알", "music_disc_flurry": "음반",
    "straw_bed": "짚 침대", "shelf_mushroom": "선반버섯", "red_shrub": "붉은 관목",
    "poplar_boat": "포플러나무 보트", "poplar_chest_boat": "상자가 실린 포플러나무 보트",
    "poplar_button": "포플러나무 버튼", "poplar_door": "포플러나무 문", "poplar_fence": "포플러나무 울타리",
    "poplar_fence_gate": "포플러나무 울타리 문", "poplar_hanging_sign": "포플러나무 매다는 표지판",
    "poplar_log": "포플러나무 원목", "poplar_planks": "포플러나무 판자",
    "poplar_pressure_plate": "포플러나무 압력판", "poplar_sapling": "포플러나무 묘목",
    "poplar_shelf": "포플러나무 선반", "poplar_sign": "포플러나무 표지판", "poplar_slab": "포플러나무 반 블록",
    "poplar_stairs": "포플러나무 계단", "poplar_trapdoor": "포플러나무 다락문", "poplar_wood": "포플러나무",
    "stripped_poplar_log": "껍질 벗긴 포플러나무 원목", "stripped_poplar_wood": "껍질 벗긴 포플러나무",
    "red_poplar_leaves": "빨간색 포플러나무 잎", "orange_poplar_leaves": "주황색 포플러나무 잎",
    "yellow_poplar_leaves": "노란색 포플러나무 잎",
    "abandoned_camp_map": "버려진 야영지 지도", "buried_ancient_city_map": "묻힌 고대 도시 지도",
    "buried_mineshaft_map": "묻힌 폐광 지도", "buried_treasure_map": "보물 지도",
    "buried_trial_chambers_map": "묻힌 시련의 회당 지도", "desert_pyramid_map": "사막 피라미드 지도",
    "desert_village_map": "사막 마을 지도", "jungle_pyramid_map": "정글 피라미드 지도",
    "ocean_monument_map": "해저 유적 지도", "plains_village_map": "평원 마을 지도",
    "savanna_village_map": "사바나 마을 지도", "snowy_village_map": "눈 덮인 마을 지도",
    "swamp_hut_map": "늪 오두막 지도", "taiga_village_map": "타이가 마을 지도",
    "warm_ocean_ruins_map": "따뜻한 바다 폐허 지도", "woodland_mansion_map": "삼림 대저택 지도",
}


def written(name):
    if name in OWN:
        return OWN[name]
    for end, word in SHAPES.items():
        if name.endswith(end) and name.removesuffix(end) in BASES:
            return BASES[name.removesuffix(end)] + word
    for color, word in COLORS.items():
        rest = name.removeprefix(color + "_")
        if rest == name:
            continue
        for mat, m in (("wool", "양털"), ("concrete", "콘크리트")):
            for end, shape in SHAPES.items():
                if rest == mat + end:
                    return f"{word} {m}{shape}"
        if rest == "cushion":
            return f"{word} 쿠션"
    sys.exit(f"no Korean name for {name}")


def items(protocol):
    with open(os.path.join(ROOT, f"versions/{protocol}/registries.json"), encoding="utf-8") as f:
        return json.load(f)["minecraft:item"]["entries"]


def main():
    with open(sys.argv[1], encoding="utf-8") as f:
        ko = json.load(f)["ko_kr"]
    old = items(765)
    out = {}
    for full in items(779):
        if full in old:
            continue
        name = full.removeprefix("minecraft:")
        out[full] = ko.get("item.minecraft." + name) or ko.get("block.minecraft." + name) or written(name)
    with open(os.path.join(ROOT, "vanilla-26.4.1/names_ko.json"), "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=0, sort_keys=True)
        f.write("\n")
    print(len(out), "names")


main()
